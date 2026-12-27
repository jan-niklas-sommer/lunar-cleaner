//! E129: host-owned paid workshop progression and the exact reusable
//! mechanical layout contract for the existing E80/E81 HomeBase anchor.
//! No second base, ledger, inventory, terrain mutation, fake scene or timer.
//! Native asset/collider readiness is mandatory before spending anything.
use crate::{
    automation::robots::Robots,
    balancing::{
        Balancing,
        campaign::{CampaignSettings, ResearchSettings, StationSettings},
        strata::WorldSeed,
    },
    economy::{
        ledger::{BuyError, Ledger},
        research::{ResearchNode, ResearchState, ResearchTrack},
    },
    game::home_base::{HomeBase, HomeBaseSettings},
    planet::{grid::PlanetGrid, volume_round::VolumeRound},
    session::{
        Players, Role, TICK_HZ,
        types::{BuildKind, BuildingId, GasFieldId, OrderId, PlayerId, RobotId, VehicleId},
    },
    supply::{
        gas::GasNetwork,
        placement::{Buildings, great_circle, surface_distance},
    },
    vehicles::fleet::{Fleet, VehicleKind},
};
use bevy::{math::DVec3, prelude::Resource};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SNAPSHOT_VERSION: u32 = 1;
pub const LAYOUT_VERSION: u32 = 1;
const ANCHOR_TOLERANCE_M: f64 = 0.02;
const FOUNDATION_TOLERANCE_M: f64 = 0.005;

/// Explicit target (never "next") so two simultaneous purchases cannot
/// accidentally buy the following stage. Only Workshop is implemented here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum StationStage {
    #[default]
    Base = 0,
    Workshop = 1,
    Hangar = 2,
    Industry = 3,
    Spaceport = 4,
}
impl StationStage {
    pub fn price(self, rules: &StationSettings) -> Option<f64> {
        (self as u8)
            .checked_sub(1)
            .and_then(|i| rules.expansion_price(i))
    }
}

/// Planet-body local AABB (x right, y out, z back), metres. Structural
/// envelopes are deliberately conservative around swept mechanical parts;
/// they are not solid collision substitutes for the actual roof/ramp/lift.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocalBounds {
    pub min: DVec3,
    pub max: DVec3,
}
impl LocalBounds {
    fn new(min: DVec3, max: DVec3) -> Result<Self, String> {
        if !min.is_finite() || !max.is_finite() || !(max - min).cmpgt(DVec3::ZERO).all() {
            return Err("E129 ungueltige lokale Baugrenzen".into());
        }
        Ok(Self { min, max })
    }
    pub fn contains(self, p: DVec3) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }
    fn encloses_planar(self, p: DVec3, radius: f64) -> bool {
        p.x >= self.min.x - radius
            && p.x <= self.max.x + radius
            && p.z >= self.min.z - radius
            && p.z <= self.max.z + radius
    }
    fn intersects_motion(self, from: DVec3, to: DVec3, radius: f64, height: f64) -> bool {
        if !from.is_finite()
            || !to.is_finite()
            || !radius.is_finite()
            || radius < 0.
            || !height.is_finite()
            || height < 0.
        {
            return true;
        }
        let lo = self.min - DVec3::new(radius, height + radius, radius);
        let hi = self.max + DVec3::new(radius, radius, radius);
        let d = to - from;
        let mut enter = 0.0f64;
        let mut exit = 1.0f64;
        for axis in 0..3 {
            if d[axis].abs() < 1e-12 {
                if from[axis] < lo[axis] || from[axis] > hi[axis] {
                    return false;
                }
            } else {
                let a = (lo[axis] - from[axis]) / d[axis];
                let b = (hi[axis] - from[axis]) / d[axis];
                enter = enter.max(a.min(b));
                exit = exit.min(a.max(b));
                if enter > exit {
                    return false;
                }
            }
        }
        true
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WorkshopZone {
    Structure,
    Ramp,
    Join,
    Workbench,
    LiftTravel,
    DoorTravel,
    Parking,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub kind: WorkshopZone,
    pub bounds: LocalBounds,
}

/// Geometry identity excludes changing thaw quantities, floating origin and
/// transient players. A new world, anchor or dimensions needs a new plan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutIdentity {
    pub version: u32,
    pub seed: WorldSeed,
    pub radius_m: f64,
    pub anchor: DVec3,
    pub forward: DVec3,
    pub spec: HomeBaseSettings,
    pub side: i8,
    pub starter_depth_mm: u64,
    pub start_radius_m: f64,
    pub start_max_slope: f64,
}
impl LayoutIdentity {
    fn from_world(
        home: &HomeBase,
        grid: &PlanetGrid,
        volume: &VolumeRound,
    ) -> Result<Self, String> {
        home.validate(grid, &home.spec)?;
        if !home.enabled
            || volume.profile.radius_m != grid.radius()
            || volume.relief.start_direction().distance(home.anchor) > 1e-8
        {
            return Err("E129 braucht echten passenden aktiven Volume-Stationsanker".into());
        }
        let slope = volume.profile.strata.relief.start_max_steigung;
        if !slope.is_finite() || slope <= 0. {
            return Err("E129 Startsteigung ungueltig".into());
        }
        Ok(Self {
            version: LAYOUT_VERSION,
            seed: volume.profile.seed,
            radius_m: grid.radius(),
            anchor: home.anchor,
            forward: home.forward,
            spec: home.spec.clone(),
            side: 1,
            starter_depth_mm: volume.relief.starter_depth_mm(),
            start_radius_m: volume.relief.start_radius_m(),
            start_max_slope: slope,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorkshopPlan {
    identity: LayoutIdentity,
    pub deck: LocalBounds,
    pub ramp: LocalBounds,
    pub roof_y: f64,
    pub lane_width_m: f64,
    pub ramp_max_slope: f64,
    pub lift_travel_m: f64,
    pub parking: [DVec3; 2],
    pub post_feet: [DVec3; 4],
    pub post_tops: [DVec3; 4],
    pub joins: [(DVec3, DVec3); 2],
    pub zones: Vec<Zone>,
    /// Named, measured local scene anchors for Claude's final module.
    pub anchors: BTreeMap<String, DVec3>,
}
impl WorkshopPlan {
    pub fn identity(&self) -> &LayoutIdentity {
        &self.identity
    }
    pub fn from_world(
        home: &HomeBase,
        grid: &PlanetGrid,
        volume: &VolumeRound,
    ) -> Result<Self, String> {
        let identity = LayoutIdentity::from_world(home, grid, volume)?;
        let s = &home.spec;
        let car_r = VehicleKind::GKlasse.hull_radius_m();
        let c = s.collision_radius_m;
        let lane = 2. * (car_r + c);
        let rim = s.post_width_m + c;
        // Separate side wing, behind the original exit: +X/+Z. Two real
        // vehicle bays, bench strip, original deck untouched. Ground below
        // remains accessible; posts carry the new beam/roof load.
        let x0 = home.deck_half_width() + 2. * c;
        let x1 = x0 + 3. * lane + 2. * rim + s.bench_depth_m + c;
        let hz = home
            .deck_half_length()
            .max(car_r + 2. * c + s.bench_width_m * 0.5);
        let z0 = -hz;
        let z1 = hz;
        let deck_y = s.deck_height_m;
        let roof_y =
            deck_y + (2. * car_r + s.hangar_clear_height_m * 0.5 + c).max(s.hangar_clear_height_m);
        let lift_travel = s.hangar_clear_height_m * 0.5;
        let r_bed = identity.radius_m - identity.starter_depth_mm as f64 / 1000.;
        if r_bed <= identity.start_radius_m {
            return Err("E129 Startkorridor zu klein fuer Standsaeulen".into());
        }
        let sag = identity.radius_m - (r_bed * r_bed - identity.start_radius_m.powi(2)).sqrt();
        let ramp_length = s
            .ramp_length_m
            .max((deck_y + sag) / identity.start_max_slope);
        let end_z = z1 + ramp_length;
        let starter_check = |p: DVec3| -> bool {
            let dir = home.point(p).normalize();
            (dir - home.anchor).length() * identity.radius_m + c <= identity.start_radius_m
        };
        let foot_y = |x: f64, z: f64| -> Result<f64, String> {
            let q = (r_bed * r_bed - x * x - z * z).sqrt() - identity.radius_m;
            let p = DVec3::new(x, q, z);
            if !q.is_finite() || !starter_check(p) {
                return Err(
                    "E129 Ausbaustelle ausserhalb des geschuetzten Starterkorridors".into(),
                );
            }
            let actual = volume
                .relief
                .ground_radius(home.point(p))
                .ok_or("E129 keine echte Fundamentprobe")?;
            if (actual - r_bed).abs() > FOUNDATION_TOLERANCE_M {
                return Err("E129 Fundament nicht auf gefrorenem Starterbett".into());
            }
            Ok(q)
        };
        let toe_y = foot_y(x1, end_z)?.min(foot_y(x0, end_z)?);
        let deck = LocalBounds::new(
            DVec3::new(x0, deck_y - s.deck_thickness_m, z0),
            DVec3::new(x1, deck_y, z1),
        )?;
        let ramp = LocalBounds::new(
            DVec3::new(x0, toe_y - s.deck_thickness_m, z1),
            DVec3::new(x1, deck_y, end_z),
        )?;
        let coords = [
            (x0 + rim, z0 + rim),
            (x0 + rim, z1 - rim),
            (x1 - rim, z0 + rim),
            (x1 - rim, z1 - rim),
        ];
        let mut post_feet = [DVec3::ZERO; 4];
        let mut post_tops = [DVec3::ZERO; 4];
        for (i, (x, z)) in coords.into_iter().enumerate() {
            post_feet[i] = DVec3::new(x, foot_y(x, z)?, z);
            post_tops[i] = DVec3::new(x, roof_y, z);
        }
        // Validate all outer corners rather than just four post points.
        for x in [x0, x1] {
            for z in [z0, z1, end_z] {
                foot_y(x, z)?;
            }
        }
        let col0 = x0 + rim + lane * 0.5;
        let col1 = col0 + lane;
        let bay_z = z0 + car_r + c;
        let lift = DVec3::new(col0, deck_y, bay_z);
        let parking = [
            DVec3::new(col1, deck_y, bay_z),
            DVec3::new(col1 + lane, deck_y, bay_z),
        ];
        // Parking second slot may be outside the safe length on a small
        // profile: refuse rather than place overlapping vehicles.
        if parking[0].distance(parking[1]) + 1e-8 < 2. * car_r + 2. * c {
            return Err("E129 zwei Stellplaetze passen nicht in diese Basis".into());
        }
        let bench = DVec3::new(
            x1 - rim - s.bench_depth_m * 0.5,
            deck_y,
            z0 + s.bench_width_m * 0.5 + c,
        );
        let post_orig = home.post_centers();
        let join_y = deck_y - s.deck_thickness_m * 0.5;
        let joins = [
            (
                DVec3::new(
                    post_orig[1].x + s.post_width_m * 0.5,
                    join_y,
                    post_orig[1].y,
                ),
                DVec3::new(coords[0].0 - s.post_width_m * 0.5, join_y, coords[0].1),
            ),
            (
                DVec3::new(
                    post_orig[3].x + s.post_width_m * 0.5,
                    join_y,
                    post_orig[3].y,
                ),
                DVec3::new(coords[1].0 - s.post_width_m * 0.5, join_y, coords[1].1),
            ),
        ];
        let base_min_y = post_feet.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let mk = |kind, min, max| {
            Ok::<Zone, String>(Zone {
                kind,
                bounds: LocalBounds::new(min, max)?,
            })
        };
        let zones = vec![
            mk(
                WorkshopZone::Workbench,
                bench - DVec3::new(s.bench_depth_m * 0.5, 0., s.bench_width_m * 0.5),
                bench
                    + DVec3::new(
                        s.bench_depth_m * 0.5,
                        s.bench_height_m,
                        s.bench_width_m * 0.5,
                    ),
            )?,
            mk(
                WorkshopZone::LiftTravel,
                lift - DVec3::new(car_r + c, s.deck_thickness_m, car_r + c),
                lift + DVec3::new(car_r + c, 2. * car_r + lift_travel, car_r + c),
            )?,
            mk(
                WorkshopZone::DoorTravel,
                DVec3::new(x0 + rim, deck_y, z1 - s.post_width_m),
                DVec3::new(x1 - rim, roof_y, z1 + s.post_width_m),
            )?,
            mk(
                WorkshopZone::Parking,
                DVec3::new(col1 - car_r - c, deck_y, parking[0].z - car_r - c),
                DVec3::new(
                    col1 + lane + car_r + c,
                    deck_y + 2. * car_r,
                    parking[1].z + car_r + c,
                ),
            )?,
            mk(
                WorkshopZone::Ramp,
                ramp.min,
                DVec3::new(ramp.max.x, deck_y + 2. * car_r, ramp.max.z),
            )?,
            mk(
                WorkshopZone::Join,
                DVec3::new(
                    post_orig[1].x - s.post_width_m * 0.5,
                    deck_y - s.deck_thickness_m,
                    z0,
                ),
                DVec3::new(
                    coords[0].0 + s.post_width_m * 0.5,
                    deck_y + s.post_width_m,
                    z1,
                ),
            )?,
            mk(
                WorkshopZone::Structure,
                DVec3::new(x0, base_min_y, z0),
                DVec3::new(x1, roof_y + s.roof_thickness_m, z1),
            )?,
        ];
        let mut anchors = BTreeMap::new();
        let mut add = |name: &str, pos| {
            anchors.insert(name.to_string(), pos);
        };
        add("WorkshopRoot", DVec3::ZERO);
        add("Deck_Origin", DVec3::new(x0, deck_y, z0));
        add("Ramp_Hinge", DVec3::new((x0 + x1) * 0.5, deck_y, z1));
        add("Ramp_Toe", DVec3::new((x0 + x1) * 0.5, toe_y, end_z));
        add("Lift_Base", lift);
        add("Lift_Max", lift + DVec3::Y * lift_travel);
        add("Door_Lower", DVec3::new((x0 + x1) * 0.5, deck_y, z1));
        add("Door_Upper", DVec3::new((x0 + x1) * 0.5, roof_y, z1));
        add("Workbench", bench);
        add(
            "ExistingBench",
            DVec3::new(home.workbench_center().x, deck_y, home.workbench_center().y),
        );
        for i in 0..2 {
            add(&format!("Parking_{i}"), parking[i]);
            add(&format!("Join_E81_{i}"), joins[i].0);
            add(&format!("Join_Workshop_{i}"), joins[i].1);
        }
        for i in 0..4 {
            add(&format!("Post_Foot_{i}"), post_feet[i]);
            add(&format!("Post_Top_{i}"), post_tops[i]);
        }
        let plan = Self {
            identity,
            deck,
            ramp,
            roof_y,
            lane_width_m: lane,
            ramp_max_slope: (deck_y - toe_y) / ramp_length,
            lift_travel_m: lift_travel,
            parking,
            post_feet,
            post_tops,
            joins,
            zones,
            anchors,
        };
        if plan.ramp_max_slope > plan.identity.start_max_slope + 1e-9 {
            return Err("E129 Rampe zu steil".into());
        }
        // Preserve actual existing spawn and first field approach.
        let empty = Players::default();
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            if plan.reserves_surface(home, home.spawn(grid, &empty, id).pos, c)
                || plan.reserves_surface(home, crate::game::round::spawn_pose(grid, id).pos, c)
            {
                return Err("E129 Ausbau sperrt urspruenglichen Spawn".into());
            }
        }
        Ok(plan)
    }
    /// Select stable side before any purchase from actual immutable gas field
    /// positions. Prefer the normal right wing; mirroring preserves the
    /// real opposite E81 post connections and all independent parking lanes.
    fn select_site(
        home: &HomeBase,
        grid: &PlanetGrid,
        volume: &VolumeRound,
        gas: &GasNetwork,
        clearance: f64,
    ) -> Result<Self, String> {
        let mut plan = Self::from_world(home, grid, volume)?;
        let gas_free = |p: &Self| {
            gas.fields
                .iter()
                .all(|g| !p.reserves_surface(home, g.pos, clearance))
        };
        if gas_free(&plan) {
            return Ok(plan);
        }
        let mirror = |p: DVec3| DVec3::new(-p.x, p.y, p.z);
        let bounds = |b: LocalBounds| {
            let a = mirror(b.min);
            let z = mirror(b.max);
            LocalBounds {
                min: a.min(z),
                max: a.max(z),
            }
        };
        plan.identity.side = -1;
        plan.deck = bounds(plan.deck);
        plan.ramp = bounds(plan.ramp);
        for p in &mut plan.parking {
            *p = mirror(*p);
        }
        for p in &mut plan.post_feet {
            *p = mirror(*p);
        }
        for p in &mut plan.post_tops {
            *p = mirror(*p);
        }
        for (a, b) in &mut plan.joins {
            *a = mirror(*a);
            *b = mirror(*b);
        }
        for z in &mut plan.zones {
            z.bounds = bounds(z.bounds);
        }
        for (name, p) in &mut plan.anchors {
            if name != "ExistingBench" {
                *p = mirror(*p);
            }
        }
        if gas_free(&plan) {
            Ok(plan)
        } else {
            Err("E129 beide Seiten durch unveraenderliche Gasfelder belegt; Modell/Standortadapter muss anderen freien Anbau finden".into())
        }
    }
    /// Real placement adapter: disallow new conflicting buildings, parking
    /// and supply corridors after ownership. Doesn't reserve/mutate ice and
    /// deliberately omits the original E80 central ramp/under-deck region.
    pub fn reserves_surface(&self, home: &HomeBase, at: DVec3, clearance: f64) -> bool {
        let Some(dir) = at.try_normalize() else {
            return false;
        };
        if !clearance.is_finite() || clearance < 0. || dir.dot(home.anchor) < 0.7 {
            return false;
        }
        let p = home.local(dir * home.radius_m);
        [self.deck, self.ramp]
            .into_iter()
            .any(|b| b.encloses_planar(p, clearance))
    }
    /// The toe must still meet the actual current Volume surface; don't
    /// fake traversability with the nominal reference sphere. Supports use
    /// fixed bed anchors and never delete ice or move existing assets.
    fn actual_toe_access(&self, home: &HomeBase, grid: &PlanetGrid, volume: &VolumeRound) -> bool {
        let y = self.anchors["Ramp_Toe"].y;
        for x in [self.ramp.min.x, self.anchors["Ramp_Toe"].x, self.ramp.max.x] {
            let p = home.point(DVec3::new(x, y, self.ramp.max.z));
            let Some(surface) = volume.outer_radius(grid, p) else {
                return false;
            };
            if (surface - p.length()).abs() > home.spec.step_height_m {
                return false;
            }
        }
        true
    }
}

/// Real loader constructs this from a resolved native scene's transformed
/// anchors and the registered collision/sweep contract. Measurements are
/// in the E81 local frame, never guessed model coordinates or a screenshot.
/// Missing model (the current repo has no workshop GLB) -> None -> no debit.
#[derive(Clone, Debug)]
pub struct InstalledWorkshopMeasurement {
    pub model_asset: String,
    pub anchors: BTreeMap<String, DVec3>,
    pub zones: Vec<Zone>,
}
#[derive(Clone, Debug)]
pub struct ReadyWorkshop {
    plan: WorkshopPlan,
}
impl ReadyWorkshop {
    pub fn verify(
        plan: &WorkshopPlan,
        measured: &InstalledWorkshopMeasurement,
    ) -> Result<Self, String> {
        if !measured.model_asset.starts_with("models/")
            || !measured.model_asset.ends_with(".glb")
            || measured.model_asset.contains("..")
        {
            return Err("E129 kein konkretes integriertes Workshop-GLB".into());
        }
        for (name, expected) in &plan.anchors {
            let actual = measured
                .anchors
                .get(name)
                .ok_or_else(|| format!("E129 Modellanker {name} fehlt"))?;
            if !actual.is_finite() || actual.distance(*expected) > ANCHOR_TOLERANCE_M {
                return Err(format!("E129 Modellanker {name} ausserhalb Vertrag"));
            }
        }
        if measured.zones != plan.zones {
            return Err("E129 native Kollisions-/Bewegungshuellengrenzen stimmen nicht".into());
        }
        Ok(Self { plan: plan.clone() })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Occupant {
    Player(PlayerId),
    Vehicle(VehicleId),
    Robot(RobotId),
    Building(BuildingId),
    Gas(GasFieldId),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blocked {
    pub occupant: Occupant,
    pub zone: WorkshopZone,
}
/// Real round resources read together in one host tick before the only debit.
pub struct WorkshopContext<'a> {
    pub home: &'a HomeBase,
    pub grid: &'a PlanetGrid,
    pub volume: &'a VolumeRound,
    pub values: &'a Balancing,
    pub players: &'a Players,
    pub fleet: &'a Fleet,
    pub robots: &'a Robots,
    pub buildings: &'a Buildings,
    pub gas: &'a GasNetwork,
}
impl WorkshopContext<'_> {
    fn blocker(&self, plan: &WorkshopPlan) -> Option<Blocked> {
        let c = self.home.spec.collision_radius_m;
        let test = |occupant, from: DVec3, to: DVec3, radius, height| {
            let from = self.home.local(from);
            let to = self.home.local(to);
            plan.zones
                .iter()
                .find(|zone| zone.bounds.intersects_motion(from, to, radius, height))
                .map(|zone| Blocked {
                    occupant,
                    zone: zone.kind,
                })
        };
        for p in self.players.0.iter().filter(|p| p.connected) {
            if let Some(b) = test(
                Occupant::Player(p.id),
                p.pose.pos,
                p.pose.pos + p.motion.velocity / TICK_HZ,
                c,
                self.values.bewegung.augenhoehe_m + c,
            ) {
                return Some(b);
            }
        }
        for (id, v) in &self.fleet.all {
            let rad = v.kind.hull_radius_m().max(v.width_m(self.values) * 0.5);
            let next = v.pos + (v.pos - v.last_pos);
            if let Some(b) = test(Occupant::Vehicle(*id), v.last_pos, next, rad, 2. * rad) {
                return Some(b);
            }
        }
        for (id, r) in &self.robots.all {
            let rad = self
                .values
                .automatisierung
                .kleiner_roboter
                .breite_m
                .max(self.values.automatisierung.grosser_roboter.breite_m)
                * 0.5;
            if let Some(b) = test(Occupant::Robot(*id), r.pos, r.pos, rad, 2. * rad) {
                return Some(b);
            }
        }
        let clearance = self.values.versorgung.bauabstand_m;
        for (id, b) in &self.buildings.all {
            if let Some(block) = test(
                Occupant::Building(*id),
                b.pos,
                b.pos,
                clearance,
                2. * clearance,
            ) {
                return Some(block);
            }
            // Supply lines occupy their complete real path, not only endpoints.
            let source = match b.kind {
                BuildKind::Pipeline { from } => Some(from),
                BuildKind::Solarzelle { speicher } => Some(speicher),
                _ => None,
            };
            if let Some(source) = source {
                let Some(from) = self.buildings.all.get(&source) else {
                    return Some(Blocked {
                        occupant: Occupant::Building(*id),
                        zone: WorkshopZone::Structure,
                    });
                };
                let Some(start) = from.pos.try_normalize() else {
                    return Some(Blocked {
                        occupant: Occupant::Building(*id),
                        zone: WorkshopZone::Structure,
                    });
                };
                let Some(end) = b.pos.try_normalize() else {
                    return Some(Blocked {
                        occupant: Occupant::Building(*id),
                        zone: WorkshopZone::Structure,
                    });
                };
                let r = self.grid.radius();
                let length = surface_distance(start, end, r);
                if !length.is_finite() {
                    return Some(Blocked {
                        occupant: Occupant::Building(*id),
                        zone: WorkshopZone::Structure,
                    });
                }
                if length <= 0.01 {
                    continue;
                }
                let Some(axis) = start.cross(end).try_normalize() else {
                    return Some(Blocked {
                        occupant: Occupant::Building(*id),
                        zone: WorkshopZone::Structure,
                    });
                };
                let nearest =
                    (self.home.anchor - axis * self.home.anchor.dot(axis)).normalize_or(start);
                let along = axis.dot(start.cross(nearest)).atan2(start.dot(nearest)) * r;
                let half = plan.identity.start_radius_m + clearance * 2.;
                let lo = (along - half).clamp(0., length);
                let hi = (along + half).clamp(0., length);
                let steps = ((hi - lo) / clearance.max(0.25)).ceil().max(1.) as usize;
                // The tested interval is bounded by the frozen starter cap,
                // rather than the length of every planet-wide utility line.
                for i in 0..=steps {
                    let p = great_circle(
                        start,
                        end,
                        (lo + (hi - lo) * i as f64 / steps as f64) / length,
                    ) * r;
                    if plan.reserves_surface(self.home, p, clearance) {
                        return Some(Blocked {
                            occupant: Occupant::Building(*id),
                            zone: WorkshopZone::Structure,
                        });
                    }
                }
            }
        }
        for g in &self.gas.fields {
            if plan.reserves_surface(self.home, g.pos, clearance) {
                return Some(Blocked {
                    occupant: Occupant::Gas(g.id),
                    zone: WorkshopZone::Structure,
                });
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkshopStatus {
    Ready,
    Purchased,
    AlreadyOwned,
    UnsupportedStage,
    MissingResearch,
    ResearchMismatch,
    LayoutMismatch,
    AwaitingAssets,
    UnsafeTerrain,
    Occupied(Blocked),
    InsufficientFunds,
    Unauthorized,
    InvalidSequence,
    StaleOrder,
    LedgerDuplicate,
    InvalidPrice,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkshopQuote {
    pub target: StationStage,
    pub current: StationStage,
    pub price: Option<f64>,
    pub status: WorkshopStatus,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkshopRequest {
    pub order: OrderId,
    pub target: StationStage,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkshopReceipt {
    pub request: WorkshopRequest,
    pub status: WorkshopStatus,
    pub charged: f64,
    pub stage: StationStage,
    pub replayed: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkshopSnapshot {
    pub schema_version: u32,
    pub profile_id: String,
    pub rules: StationSettings,
    pub layout: LayoutIdentity,
    pub stage: StationStage,
}
#[derive(Resource, Clone, Debug)]
pub struct WorkshopState {
    profile_id: String,
    rules: StationSettings,
    research_rules: ResearchSettings,
    plan: WorkshopPlan,
    stage: StationStage,
    last: BTreeMap<PlayerId, WorkshopReceipt>,
}
impl WorkshopState {
    pub fn from_frozen(
        config: &CampaignSettings,
        home: &HomeBase,
        grid: &PlanetGrid,
        volume: &VolumeRound,
        gas: &GasNetwork,
        values: &Balancing,
    ) -> Result<Self, String> {
        config.validate()?;
        Ok(Self {
            profile_id: config.profil_id.clone(),
            rules: config.station.clone(),
            research_rules: config.forschung.clone(),
            plan: WorkshopPlan::select_site(
                home,
                grid,
                volume,
                gas,
                values.versorgung.bauabstand_m,
            )?,
            stage: StationStage::Base,
            last: BTreeMap::new(),
        })
    }
    pub fn stage(&self) -> StationStage {
        self.stage
    }
    pub fn plan(&self) -> &WorkshopPlan {
        &self.plan
    }
    pub fn snapshot(&self) -> WorkshopSnapshot {
        WorkshopSnapshot {
            schema_version: SNAPSHOT_VERSION,
            profile_id: self.profile_id.clone(),
            rules: self.rules.clone(),
            layout: self.plan.identity.clone(),
            stage: self.stage,
        }
    }
    pub fn restore(
        config: &CampaignSettings,
        home: &HomeBase,
        grid: &PlanetGrid,
        volume: &VolumeRound,
        gas: &GasNetwork,
        values: &Balancing,
        research: &ResearchState,
        snapshot: WorkshopSnapshot,
    ) -> Result<Self, String> {
        let mut s = Self::from_frozen(config, home, grid, volume, gas, values)?;
        if snapshot.schema_version != SNAPSHOT_VERSION
            || snapshot.profile_id != s.profile_id
            || snapshot.rules != s.rules
            || snapshot.layout != s.plan.identity
        {
            return Err(
                "E129 Snapshot passt nicht zu eingefrorener Welt/Preis/Layout-Version".into(),
            );
        }
        if snapshot.stage > StationStage::Workshop
            || !s.research_matches(research)
            || (snapshot.stage == StationStage::Workshop
                && !research.owns(ResearchNode::new(ResearchTrack::Engineering, 1)))
        {
            return Err("E129 Snapshot hat unbekannte oder nicht erforschte Ausbaustufe".into());
        }
        s.stage = snapshot.stage;
        Ok(s)
    }
    fn research_matches(&self, research: &ResearchState) -> bool {
        let r = research.snapshot();
        r.profile_id == self.profile_id && r.rules == self.research_rules
    }
    pub fn forget_player_orders(&mut self, player: PlayerId) {
        self.last.remove(&player);
    }
    pub fn quote(
        &self,
        ctx: &WorkshopContext,
        research: &ResearchState,
        ledger: &Ledger,
        target: StationStage,
        ready: Option<&ReadyWorkshop>,
    ) -> WorkshopQuote {
        let price = target.price(&self.rules);
        let status = if target <= self.stage {
            WorkshopStatus::AlreadyOwned
        } else if target != StationStage::Workshop {
            WorkshopStatus::UnsupportedStage
        } else if !self.research_matches(research) {
            WorkshopStatus::ResearchMismatch
        } else if !research.owns(ResearchNode::new(ResearchTrack::Engineering, 1)) {
            WorkshopStatus::MissingResearch
        } else if ctx.values.homebase != ctx.home.spec
            || LayoutIdentity::from_world(ctx.home, ctx.grid, ctx.volume)
                .map(|mut id| {
                    id.side = self.plan.identity.side;
                    id
                })
                .ok()
                .as_ref()
                != Some(&self.plan.identity)
        {
            WorkshopStatus::LayoutMismatch
        } else if ready.is_none_or(|r| r.plan != self.plan) {
            WorkshopStatus::AwaitingAssets
        } else if !self.plan.actual_toe_access(ctx.home, ctx.grid, ctx.volume) {
            WorkshopStatus::UnsafeTerrain
        } else if let Some(block) = ctx.blocker(&self.plan) {
            WorkshopStatus::Occupied(block)
        } else if price.is_none_or(|p| !p.is_finite() || p <= 0.) {
            WorkshopStatus::InvalidPrice
        } else if ledger.affordability(price.unwrap()).is_err() {
            WorkshopStatus::InsufficientFunds
        } else {
            WorkshopStatus::Ready
        };
        WorkshopQuote {
            target,
            current: self.stage,
            price,
            status,
        }
    }
    pub fn purchase(
        &mut self,
        ctx: &WorkshopContext,
        research: &ResearchState,
        ledger: &mut Ledger,
        role: Role,
        request: WorkshopRequest,
        ready: Option<&ReadyWorkshop>,
    ) -> WorkshopReceipt {
        let actor = request.order.player;
        let receipt = |status, charged, stage, replayed| WorkshopReceipt {
            request,
            status,
            charged,
            stage,
            replayed,
        };
        if role == Role::Guest
            || !matches!(actor, PlayerId::HOST | PlayerId::GUEST)
            || (role == Role::Solo && actor != PlayerId::HOST)
            || !ctx.players.get(actor).is_some_and(|p| p.connected)
        {
            return receipt(WorkshopStatus::Unauthorized, 0., self.stage, false);
        }
        if request.order.seq == 0 {
            return receipt(WorkshopStatus::InvalidSequence, 0., self.stage, false);
        }
        if let Some(last) = self.last.get(&actor) {
            if last.request == request {
                return receipt(last.status, 0., self.stage, true);
            }
            if request.order.seq <= last.request.order.seq {
                return receipt(WorkshopStatus::StaleOrder, 0., self.stage, false);
            }
        }
        let quote = self.quote(ctx, research, ledger, request.target, ready);
        let (status, charged) = if quote.status == WorkshopStatus::Ready {
            let price = quote.price.expect("validated E129 price");
            match ledger.buy(request.order, price) {
                Ok(()) => {
                    self.stage = request.target;
                    (WorkshopStatus::Purchased, price)
                }
                Err(BuyError::Duplicate) => (WorkshopStatus::LedgerDuplicate, 0.),
                Err(BuyError::NotEnoughMoney) => (WorkshopStatus::InsufficientFunds, 0.),
                Err(BuyError::InvalidPrice) => (WorkshopStatus::InvalidPrice, 0.),
            }
        } else {
            (quote.status, 0.)
        };
        let r = receipt(status, charged, self.stage, false);
        self.last.insert(actor, r);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        economy::{
            ledger::LedgerPlugin,
            research::{PurchaseStatus, ResearchRequest},
        },
        planet::ice::IceWorld,
        session::{self, RoundSetup, SessionPlugin, types::PlayerPose},
        vehicles::fleet::Vehicle,
    };
    use bevy::{prelude::*, state::app::StatesPlugin};
    struct Fixture {
        cfg: CampaignSettings,
        values: Balancing,
        home: HomeBase,
        grid: PlanetGrid,
        ice: IceWorld,
        players: Players,
        fleet: Fleet,
        robots: Robots,
        buildings: Buildings,
        gas: GasNetwork,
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
            // Deliberate test budget; use the actual shared ledger setup and
            // purchase path, no change to the production TOML.
            values.wirtschaft.startgeld = 7000. + values.werkzeuge["atem"].preis;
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
            let w = app.world_mut();
            session::begin_campaign_volume_session(
                w,
                Role::Host,
                PlayerId::HOST,
                values,
                profile,
                cfg.clone(),
            )
            .unwrap();
            for id in [PlayerId::HOST, PlayerId::GUEST] {
                let pose = crate::game::home_base::spawn_for(w, id);
                w.resource_mut::<Players>().join(id, pose);
            }
            Self {
                cfg,
                values: w.remove_resource::<Balancing>().unwrap(),
                home: w.remove_resource::<HomeBase>().unwrap(),
                grid: w.remove_resource::<PlanetGrid>().unwrap(),
                ice: w.remove_resource::<IceWorld>().unwrap(),
                players: w.remove_resource::<Players>().unwrap(),
                fleet: Fleet::default(),
                robots: Robots::default(),
                buildings: Buildings::default(),
                gas: w.remove_resource::<GasNetwork>().unwrap(),
                ledger: w.remove_resource::<Ledger>().unwrap(),
            }
        }
        fn volume(&self) -> &VolumeRound {
            self.ice.volume().unwrap()
        }
        fn state(&self) -> WorkshopState {
            WorkshopState::from_frozen(
                &self.cfg,
                &self.home,
                &self.grid,
                self.volume(),
                &self.gas,
                &self.values,
            )
            .unwrap()
        }
        fn context(&self) -> WorkshopContext<'_> {
            WorkshopContext {
                home: &self.home,
                grid: &self.grid,
                volume: self.volume(),
                values: &self.values,
                players: &self.players,
                fleet: &self.fleet,
                robots: &self.robots,
                buildings: &self.buildings,
                gas: &self.gas,
            }
        }
        fn research(&mut self) -> ResearchState {
            let mut s = ResearchState::from_frozen(&self.cfg).unwrap();
            let req = ResearchRequest {
                order: OrderId {
                    player: PlayerId::HOST,
                    seq: 1,
                },
                target: ResearchNode::new(ResearchTrack::Engineering, 1),
            };
            assert_eq!(
                s.purchase(&mut self.ledger, Role::Host, &self.players, req)
                    .status,
                PurchaseStatus::Purchased
            );
            s
        }
        fn buy(
            &mut self,
            state: &mut WorkshopState,
            research: &ResearchState,
            role: Role,
            req: WorkshopRequest,
            ready: Option<&ReadyWorkshop>,
        ) -> WorkshopReceipt {
            // Borrow the actual disjoint resources at a single transaction.
            let ctx = WorkshopContext {
                home: &self.home,
                grid: &self.grid,
                volume: self.ice.volume().unwrap(),
                values: &self.values,
                players: &self.players,
                fleet: &self.fleet,
                robots: &self.robots,
                buildings: &self.buildings,
                gas: &self.gas,
            };
            state.purchase(&ctx, research, &mut self.ledger, role, req, ready)
        }
        fn move_player(&mut self, id: PlayerId, pos: DVec3) {
            self.players.get_mut(id).unwrap().pose = PlayerPose {
                pos,
                look: pos.normalize().any_orthonormal_vector(),
            };
        }
    }
    fn req(player: PlayerId, seq: u32) -> WorkshopRequest {
        WorkshopRequest {
            order: OrderId { player, seq },
            target: StationStage::Workshop,
        }
    }
    // Strictly CPU transaction test witness. No file, native ready claim,
    // GLB or collision plugin is synthesized; production must use verify.
    fn logic_only(plan: &WorkshopPlan) -> ReadyWorkshop {
        ReadyWorkshop { plan: plan.clone() }
    }

    #[test]
    fn e129_real_seed_station_plan_and_paid_concurrent_host_guest_on_rejoin() {
        let mut f = Fixture::new(42);
        let mut state = f.state();
        let plan = state.plan().clone();
        let original = f.home.clone();
        let fresh = Fixture::new(42);
        assert_eq!(plan, *fresh.state().plan());
        assert!(plan.lane_width_m >= 2. * VehicleKind::GKlasse.hull_radius_m());
        assert!(
            plan.parking[0].distance(plan.parking[1]) >= 2. * VehicleKind::GKlasse.hull_radius_m()
        );
        assert!(plan.ramp_max_slope <= plan.identity.start_max_slope + 1e-8);
        assert!(plan.actual_toe_access(&f.home, &f.grid, f.volume()));
        for p in plan.post_feet {
            let p = f.home.point(p);
            let bed = f.volume().relief.ground_radius(p).unwrap();
            assert!((p.length() - bed).abs() < FOUNDATION_TOLERANCE_M);
        }
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            assert!(!plan.reserves_surface(
                &f.home,
                f.home.spawn(&f.grid, &Players::default(), id).pos,
                f.home.spec.collision_radius_m
            ));
            for i in 0..=20 {
                let z = f.home.ramp_front_z() * i as f64 / 20.;
                let p = f.home.point(DVec3::new(0., 0., z));
                assert!(!plan.reserves_surface(&f.home, p, f.home.spec.collision_radius_m));
            }
            assert!(!plan.reserves_surface(
                &f.home,
                crate::game::round::spawn_pose(&f.grid, id).pos,
                f.home.spec.collision_radius_m
            ));
        }
        assert!(!plan.reserves_surface(&f.home, f.home.origin(), f.home.spec.collision_radius_m));
        assert!(f.gas.fields.iter().all(|g| !plan.reserves_surface(
            &f.home,
            g.pos,
            f.values.versorgung.bauabstand_m
        )));
        let ready = logic_only(&plan);
        let none = ResearchState::from_frozen(&f.cfg).unwrap();
        assert_eq!(
            state
                .quote(
                    &f.context(),
                    &none,
                    &f.ledger,
                    StationStage::Workshop,
                    Some(&ready)
                )
                .status,
            WorkshopStatus::MissingResearch
        );
        let research = f.research();
        let before = f.ledger.money;
        let removed = f.volume().removed_m3();
        let completed = f.ledger.completed;
        assert_eq!(
            state
                .quote(
                    &f.context(),
                    &research,
                    &f.ledger,
                    StationStage::Workshop,
                    None
                )
                .status,
            WorkshopStatus::AwaitingAssets
        );
        let reject = f.buy(
            &mut state,
            &research,
            Role::Host,
            req(PlayerId::HOST, 2),
            None,
        );
        assert_eq!(reject.status, WorkshopStatus::AwaitingAssets);
        assert_eq!(f.ledger.money, before);
        let a = f.buy(
            &mut state,
            &research,
            Role::Host,
            req(PlayerId::HOST, 3),
            Some(&ready),
        );
        let b = f.buy(
            &mut state,
            &research,
            Role::Host,
            req(PlayerId::GUEST, 1),
            Some(&ready),
        );
        assert_eq!(a.status, WorkshopStatus::Purchased);
        assert_eq!(b.status, WorkshopStatus::AlreadyOwned);
        let price = f.cfg.station.werkstatt_preis;
        assert_eq!(a.charged, price);
        assert_eq!(b.charged, 0.);
        assert_eq!(f.ledger.money, before - price);
        let duplicate = f.buy(
            &mut state,
            &research,
            Role::Host,
            req(PlayerId::HOST, 3),
            Some(&ready),
        );
        assert!(duplicate.replayed);
        assert_eq!(duplicate.charged, 0.);
        let snapshot = state.snapshot();
        let bytes = postcard::to_stdvec(&snapshot).unwrap();
        let decoded = postcard::from_bytes(&bytes).unwrap();
        let mut restored = WorkshopState::restore(
            &f.cfg,
            &f.home,
            &f.grid,
            f.volume(),
            &f.gas,
            &f.values,
            &research,
            decoded,
        )
        .unwrap();
        assert_eq!(restored.snapshot(), snapshot);
        assert_eq!(restored.plan(), &plan);
        f.ledger.forget_orders(PlayerId::GUEST);
        restored.forget_player_orders(PlayerId::GUEST);
        let after = f.buy(
            &mut restored,
            &research,
            Role::Host,
            req(PlayerId::GUEST, 1),
            Some(&ready),
        );
        assert_eq!(after.status, WorkshopStatus::AlreadyOwned);
        assert_eq!(after.charged, 0.);
        assert_eq!(f.ledger.money, before - price);
        assert_eq!(f.volume().removed_m3(), removed);
        assert_eq!(f.ledger.completed, completed);
        assert_eq!(f.home.anchor, original.anchor);
        assert_eq!(f.home.spec, original.spec);
        assert_eq!(
            restored
                .quote(
                    &f.context(),
                    &research,
                    &f.ledger,
                    StationStage::Hangar,
                    Some(&ready)
                )
                .status,
            WorkshopStatus::UnsupportedStage
        );
        let mut wrong = snapshot;
        wrong.layout.anchor = DVec3::ZERO;
        assert!(
            WorkshopState::restore(
                &f.cfg,
                &f.home,
                &f.grid,
                f.volume(),
                &f.gas,
                &f.values,
                &research,
                wrong
            )
            .is_err()
        );
        println!(
            "E129 seed42 side={} wing {:?} ramp toe {:?} slope={:.4} actual team debit={:.2}; stable {} bytes",
            plan.identity.side,
            plan.deck,
            plan.anchors["Ramp_Toe"],
            plan.ramp_max_slope,
            price,
            bytes.len()
        );
    }
    #[test]
    fn e129_actual_occupants_leave_together_then_debit_once_no_teleports_or_refunds() {
        let mut f = Fixture::new(42);
        let mut state = f.state();
        let plan = state.plan().clone();
        let research = f.research();
        let ready = logic_only(&plan);
        let before = f.ledger.money;
        let origins = [
            f.players.get(PlayerId::HOST).unwrap().pose.pos,
            f.players.get(PlayerId::GUEST).unwrap().pose.pos,
        ];
        for (i, id) in [PlayerId::HOST, PlayerId::GUEST].into_iter().enumerate() {
            f.move_player(id, f.home.point(plan.parking[i]));
        }
        let a = f.buy(
            &mut state,
            &research,
            Role::Host,
            req(PlayerId::HOST, 3),
            Some(&ready),
        );
        assert!(matches!(
            a.status,
            WorkshopStatus::Occupied(Blocked {
                occupant: Occupant::Player(_),
                ..
            })
        ));
        assert_eq!(a.charged, 0.);
        assert_eq!(f.ledger.money, before);
        for (i, id) in [PlayerId::HOST, PlayerId::GUEST].into_iter().enumerate() {
            f.move_player(id, origins[i]);
        }
        let vpos = f.home.point(plan.anchors["Lift_Base"]);
        let id = VehicleId(7);
        f.fleet.all.insert(
            id,
            Vehicle {
                id,
                kind: VehicleKind::GKlasse,
                pos: vpos,
                last_pos: vpos,
                forward: f.home.forward,
                speed: 0.,
                breite_stufe: 0,
                tempo_stufe: 0,
                driver: None,
                intent: Default::default(),
                energy: 0.,
                working: false,
                flying: false,
            },
        );
        let b = f.buy(
            &mut state,
            &research,
            Role::Host,
            req(PlayerId::GUEST, 1),
            Some(&ready),
        );
        assert!(matches!(
            b.status,
            WorkshopStatus::Occupied(Blocked {
                occupant: Occupant::Vehicle(_),
                zone: WorkshopZone::LiftTravel
            })
        ));
        assert_eq!(f.fleet.all[&id].pos, vpos);
        assert_eq!(f.ledger.money, before);
        f.fleet.all.clear();
        let bad = f.buy(
            &mut state,
            &research,
            Role::Guest,
            req(PlayerId::GUEST, 2),
            Some(&ready),
        );
        assert_eq!(bad.status, WorkshopStatus::Unauthorized);
        let money = Ledger::default();
        assert_eq!(
            state
                .quote(
                    &f.context(),
                    &research,
                    &money,
                    StationStage::Workshop,
                    Some(&ready)
                )
                .status,
            WorkshopStatus::InsufficientFunds
        );
        let c = f.buy(
            &mut state,
            &research,
            Role::Host,
            req(PlayerId::GUEST, 2),
            Some(&ready),
        );
        assert_eq!(c.status, WorkshopStatus::Purchased);
        assert_eq!(f.ledger.money, before - f.cfg.station.werkstatt_preis);
        for (i, id) in [PlayerId::HOST, PlayerId::GUEST].into_iter().enumerate() {
            assert_eq!(f.players.get(id).unwrap().pose.pos, origins[i]);
        }
    }
    #[test]
    fn e129_unready_or_bad_model_contract_never_accepted() {
        let f = Fixture::new(42);
        let state = f.state();
        let plan = state.plan();
        let empty = InstalledWorkshopMeasurement {
            model_asset: String::new(),
            anchors: BTreeMap::new(),
            zones: vec![],
        };
        assert!(ReadyWorkshop::verify(plan, &empty).is_err());
        // Negative measurement example only; do not manufacture a positive
        // loaded-model witness before the actual Claude asset is delivered.
        let mut bad = InstalledWorkshopMeasurement {
            model_asset: "models/workshop.glb".into(),
            anchors: plan.anchors.clone(),
            zones: plan.zones.clone(),
        };
        *bad.anchors.get_mut("Lift_Max").unwrap() += DVec3::X * 0.1;
        assert!(ReadyWorkshop::verify(plan, &bad).is_err());
        assert!(
            plan.zones
                .iter()
                .any(|z| z.kind == WorkshopZone::DoorTravel)
        );
    }
}
