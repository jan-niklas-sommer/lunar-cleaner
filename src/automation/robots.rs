//! Kauf, Zuweisung und Darstellung der beiden Auftauroboter.
use super::routes::{SweepRoute, ground_distance};
use crate::{
    balancing::{
        Balancing, RobotSettings,
        strata::{ToolFamily, WorldProfile},
    },
    economy::ledger::{BuyError, Ledger},
    game::home_base::HomeBase,
    models::{
        bots::{RobotModelId, robot_slot},
        registry::ModelFallback,
    },
    palette,
    planet::{depth_store::DepthCell, grid::PlanetGrid, ice::IceWorld, patch::PatchKey},
    session::{
        GameState, PlayerState, Players, ReplicateAppExt, RoundSetup, SimSet, SnapshotEpoch,
        TickActions, TickHits, types::*,
    },
    shop::PurchaseFeedback,
    supply::placement::Buildings,
    tools::thermal,
    vehicles::{
        fleet::{Fleet, tangent},
        terrain_contact::{
            BlockReason, ContactSpec, ContactSurface, GroundSample, VolumeContact,
            parking_pose, support_frame, traverse_ground, StationHull, station_robot_contact, detour_surface,
        },
    },
    world_origin::AbsolutePosition,
};
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
};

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

/// E230: exact local input of a real terrain-contact query. Retain the
/// authoritative *sampled* clipped E97 cell, not a guessed patch centre or
/// whole-world dirty epoch. A heat-only residual is not a geometry change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SupportCell {
    key: PatchKey,
    x: u8,
    y: u8,
}
#[derive(Default)]
struct SupportReads {
    cells: BTreeMap<SupportCell, u32>,
    // Only R9 opt-in: bounded actual COW patch dependency stamps, including
    // potentially future edits. Weak stamps do not retain old voxel data.
    shoulder_patches: BTreeMap<PatchKey, crate::planet::depth_store::GeometryPatchStamp>,
}
impl std::ops::Deref for SupportReads {
    type Target = BTreeMap<SupportCell, u32>;
    fn deref(&self) -> &Self::Target {
        &self.cells
    }
}
impl std::ops::DerefMut for SupportReads {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.cells
    }
}
impl SupportReads {
    fn record_shoulder(&mut self, exc: &crate::planet::excavation::ExcavationWorld, key: PatchKey) {
        for k in crate::planet::smooth_edit::dependency_patches(key) {
            self.shoulder_patches
                .entry(k)
                .or_insert_with(|| exc.depth().geometry_stamp(k));
        }
    }
}

fn reads_current(terrain: &VolumeContact<'_>, reads: &SupportReads) -> bool {
    let excavation = &terrain.volume.excavation;
    !reads.is_empty()
        && reads.iter().all(|(cell, stamp)| {
            let removed = if excavation.is_complete(cell.key.hex) {
                Some(DepthCell::FINISHED.removed_mm)
            } else {
                excavation
                    .depth()
                    .cell_at(cell.key, cell.x, cell.y)
                    .ok()
                    .map(|d| d.removed_mm)
            };
            removed == Some(*stamp)
        })
        && reads
            .shoulder_patches
            .iter()
            .all(|(k, stamp)| excavation.depth().matches_geometry_stamp(*k, stamp))
}

/// Record the existing solver's real calls, including centre clearance and
/// every configured perimeter load point. No copied support geometry or
/// inferred radius/step/normal. Only on a cache miss: an unchanged parked bot
/// needs sparse integer DepthStore reads, not a second fit of the plane.
struct TracedSupport<'a, 'world> {
    terrain: &'a VolumeContact<'world>,
    reads: RefCell<Option<SupportReads>>,
    smoothing: bool,
    shoulder: bool,
}
impl<'a, 'world> TracedSupport<'a, 'world> {
    fn new(terrain: &'a VolumeContact<'world>) -> Self {
        Self::with_smoothing(terrain, crate::planet::smooth_surface::enabled())
    }
    fn with_smoothing(terrain: &'a VolumeContact<'world>, smoothing: bool) -> Self {
        Self {
            terrain,
            reads: RefCell::new(Some(SupportReads::default())),
            smoothing,
            shoulder: smoothing && crate::planet::smooth_edit::enabled(),
        }
    }
    fn finish(self) -> Option<SupportReads> {
        self.reads.into_inner().filter(|reads| !reads.is_empty())
    }
}
impl ContactSurface for TracedSupport<'_, '_> {
    fn reference_radius_m(&self) -> f64 {
        self.terrain.reference_radius_m()
    }
    fn sample_step_m(&self) -> f64 {
        self.terrain.sample_step_m()
    }
    fn step_assist_m(&self, class_step_m: f64) -> f64 {
        if self.smoothing {
            crate::planet::smooth_surface::step_assist_m(class_step_m)
        } else {
            0.
        }
    }
    fn sample(&self, dir: DVec3) -> Option<GroundSample> {
        let sample = if self.smoothing {
            self.terrain.sample_continuous_with_edit(dir, self.shoulder)
        } else {
            self.terrain.sample_exact(dir)
        };
        let volume = self.terrain.volume;
        let mut reads = self.reads.borrow_mut();
        if let Some(trace) = reads.as_mut() {
            let baseline = volume.strata.baseline(self.terrain.grid, &volume.relief);
            if let Some(dir) = dir.try_normalize().filter(|_| sample.is_some()) {
                // VolumeContact::sample normalizes once before the same
                // authoritative query; mirror that input exactly.
                if let Ok(actual) = volume
                    .excavation
                    .sample_at(self.terrain.grid, &baseline, dir)
                {
                    let mut record = |c: &crate::planet::excavation::SurfaceColumn| {
                        trace.insert(
                            SupportCell {
                                key: c.key,
                                x: c.x,
                                y: c.y,
                            },
                            c.cell.removed_mm,
                        );
                        // The R9 wider conservatively derived centre can
                        // change when any actual patch in its half-patch halo
                        // changes later; fan neighbours can straddle patches.
                        // Record the true potential owners even if presently
                        // pristine. R8/legacy keep original per-cell reads.
                        if self.shoulder && c.remaining_m() > 0. {
                            trace.record_shoulder(&volume.excavation, c.key);
                        }
                    };
                    record(&actual);
                    // A neighboring edit can change the shared radial fan
                    // even with the true footprint column unchanged. Record
                    // only its possible quadrant samples (including future
                    // edits to currently pristine cells), not entire patches.
                    let mut valid = true;
                    if self.smoothing && actual.remaining_m() > 0. {
                        if let Some(neighbors) =
                            crate::planet::smooth_surface::fan_dependency_directions(
                                self.terrain.grid,
                                dir,
                            )
                        {
                            for d in neighbors {
                                if let Ok(c) =
                                    volume.excavation.sample_at(self.terrain.grid, &baseline, d)
                                {
                                    record(&c);
                                } else {
                                    valid = false;
                                    break;
                                }
                            }
                        }
                    }
                    if valid {
                        return sample;
                    }
                }
            }
            // Failed/invalid support is never certified by an incomplete
            // dependency set. This leaves the original solver fail-safe.
            *reads = None;
        }
        sample
    }
}

#[derive(Clone)]
struct SupportPose {
    key: String,
    width: f64,
    pos: DVec3,
    forward: DVec3,
}
impl SupportPose {
    fn new(robot: &Robot, width: f64) -> Self {
        Self {
            key: robot.key.clone(),
            width,
            pos: robot.pos,
            forward: robot.forward,
        }
    }
    fn matches(&self, robot: &Robot, width: f64) -> bool {
        self.key == robot.key
            && self.width == width
            && self.pos == robot.pos
            && self.forward == robot.forward
    }
}
struct ParkedSupport {
    pose: SupportPose,
    reads: SupportReads,
}
struct VisualSupport {
    pose: SupportPose,
    reads: SupportReads,
    rotation: Quat,
}
struct SupportContext {
    epoch: Option<u64>,
    profile: WorldProfile,
    start: DVec3,
    radius: f64,
    fields: usize,
}
/// Local derived cache only, never registered for replication/save. Motion
/// belongs to the host; visual support belongs to each local view. Both use
/// the same actual E97 samples and are invalidated across snapshot epochs.
#[derive(Resource, Default)]
struct RobotContacts {
    context: Option<SupportContext>,
    parked: BTreeMap<RobotId, ParkedSupport>,
    visual: BTreeMap<RobotId, VisualSupport>,
    #[cfg(test)]
    parked_solves: BTreeMap<RobotId, usize>,
    #[cfg(test)]
    visual_solves: BTreeMap<RobotId, usize>,
}
impl RobotContacts {
    fn sync_context(&mut self, terrain: Option<&VolumeContact<'_>>, epoch: Option<u64>) -> bool {
        let same = match (&self.context, terrain) {
            (None, None) => true,
            (Some(old), Some(c)) => {
                old.epoch == epoch
                    && old.profile == *c.profile()
                    && old.start == c.volume.relief.start_direction()
                    && old.radius == c.grid.radius()
                    && old.fields == c.grid.len()
            }
            _ => false,
        };
        if same {
            return false;
        }
        self.parked.clear();
        self.visual.clear();
        self.context = terrain.map(|c| SupportContext {
            epoch,
            profile: c.profile().clone(),
            start: c.volume.relief.start_direction(),
            radius: c.grid.radius(),
            fields: c.grid.len(),
        });
        true
    }
}

/// Write the replicated resource only if a real state member changes. No
/// new event or on-wire field; actual changing motion still has its original
/// exact pose and will be streamed by StateSender at the existing rate.
fn update_robot_pose(
    robots: &mut ResMut<Robots>,
    current: &Robot,
    pos: DVec3,
    forward: DVec3,
    working: bool,
) {
    if current.pos != pos || current.forward != forward || current.working != working {
        let robot = robots.all.get_mut(&current.id).unwrap();
        robot.pos = pos;
        robot.forward = forward;
        robot.working = working;
    }
}

/// Only suppress floating-point normalization noise for an in-place, fully
/// determined resting result. 1 nm is a million times smaller than one E97
/// depth millimetre. Actual resettle, motion or invalid support never takes
/// this branch; an arbitrarily small legitimate change is still sampled.
fn same_resting_pose(
    current: &Robot,
    accepted: &crate::vehicles::terrain_contact::Traversal,
) -> bool {
    !matches!(
        accepted.blocked,
        Some(BlockReason::Settling | BlockReason::Invalid | BlockReason::Station)
    ) && current.pos.distance(accepted.pos) <= 1e-9
        && current.forward.distance(accepted.forward) <= 1e-12
}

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

// Sampling resolution, not game range or model size. Every candidate must
// remain inside the original Balancing interaction distance. At most 1 + 7×16
// support checks per ordinary purchase; occupied candidates never query ice.
const PARKING_ANGLES: usize = 16;
const PARKING_RADII: usize = 6;
const NO_PARKING: &str =
    "Kein freier, tragfähiger Roboter-Stellplatz in Reichweite. Geh ein Stück weiter.";

fn robot_radius(settings: &RobotSettings, spec: Option<&ContactSpec>) -> Option<f64> {
    // All current robot art and the loading blockout scale uniformly by
    // breite_m. A full width circumscribes the asymmetric front nozzles and
    // tracks (not merely the smaller contact points), in every orientation.
    // Include a larger frozen support footprint if the profile specifies one.
    let width = settings.breite_m;
    if !width.is_finite() || width <= 0.0 {
        return None;
    }
    Some(width.max(spec.map_or(0.0, ContactSpec::half_extent)))
}

#[derive(Clone, Copy)]
struct OccupiedPoint {
    pos: DVec3,
    radius: f64,
}
impl OccupiedPoint {
    fn new(pos: DVec3, radius: f64) -> Option<Self> {
        (pos.is_finite() && pos.try_normalize().is_some() && radius.is_finite() && radius >= 0.0)
            .then_some(Self { pos, radius })
    }
    fn clear(self, pos: DVec3, clearance: f64, reference: f64) -> bool {
        // On exposed depressions the local radial metre can be shorter than
        // the reference-sphere metre. Never overestimate the angular gap.
        let local = reference.min(pos.length()).min(self.pos.length());
        let angle = ground_distance(self.pos, pos, 1.0);
        2.0 * local * (angle * 0.5).sin() >= self.radius + clearance
    }
}

#[derive(Clone, Copy)]
struct PipeFootprint {
    from: DVec3,
    to: DVec3,
    radius: f64,
}
impl PipeFootprint {
    fn clear(self, pos: DVec3, clearance: f64, reference: f64) -> bool {
        let local = reference
            .min(pos.length())
            .min(self.from.length())
            .min(self.to.length());
        let (a, b, point) = (self.from.normalize(), self.to.normalize(), pos.normalize());
        let mut angle = point.angle_between(a).min(point.angle_between(b));
        // Existing pipes follow the shorter great circle, including their
        // volume-mode support path. Protect the entire surface projection,
        // not just two tap centres. No duplicate expensive terrain survey.
        if let Some(axis) = a.cross(b).try_normalize() {
            if let Some(closest) = point.reject_from_normalized(axis).try_normalize() {
                if a.cross(closest).dot(axis) >= 0.0 && closest.cross(b).dot(axis) >= 0.0 {
                    angle = angle.min(point.angle_between(closest));
                }
            }
        }
        2.0 * local * (angle * 0.5).sin() >= self.radius + clearance
    }
}

struct Occupancy {
    points: Vec<OccupiedPoint>,
    pipes: Vec<PipeFootprint>,
}
impl Occupancy {
    fn gather(
        b: &Balancing,
        players: &Players,
        robots: &Robots,
        fleet: &Fleet,
        buildings: &Buildings,
        contact: Option<&VolumeContact<'_>>,
    ) -> Option<Self> {
        let mut points = Vec::new();
        let mut pipes = Vec::new();
        let profile = contact.map(|c| &c.profile().strata.fahrwerk);
        let mut push = |pos, radius| {
            points.push(OccupiedPoint::new(pos, radius)?);
            Some(())
        };
        // Same player footprint configured for homebase walking/contact.
        for p in players.0.iter().filter(|p| p.connected) {
            push(p.pose.pos, b.homebase.collision_radius_m)?;
        }
        for r in robots.all.values() {
            let config = settings(b, &r.key)?;
            let spec = if let Some(profile) = profile {
                Some(profile.robot(&r.key, config.breite_m)?)
            } else {
                None
            };
            push(r.pos, robot_radius(config, spec.as_ref())?)?;
        }
        for v in fleet.all.values() {
            // Existing canonical vehicle hull clearance; flying/hovering
            // vehicles are conservatively reserved in projection as before.
            let radius = v
                .kind
                .hull_radius_m()
                .max(profile.map_or(0.0, |p| p.vehicle(v.kind).half_extent()));
            push(v.pos, radius)?;
        }
        let building_clearance = b.versorgung.bauabstand_m * 0.5;
        for building in buildings.all.values() {
            let key = match building.kind {
                BuildKind::Gasanschluss { .. } => "gasanschluss",
                BuildKind::Pipeline { .. } => "pipeline",
                BuildKind::Speicher => "speicher",
                BuildKind::Solarzelle { .. } => "solarzelle",
            };
            let footprint = profile.and_then(|p| p.fundamente.get(key));
            let radius = building_clearance
                .max(footprint.map_or(0.0, |f| f.half_extent().max(f.modell_breite_m)));
            push(building.pos, radius)?;
            if let BuildKind::Pipeline { from } = building.kind {
                let from = buildings.all.get(&from)?.pos;
                // Existing support footprint in volume mode, and half the
                // configured building separation in legacy area mode.
                let radius = footprint.map_or(building_clearance, ContactSpec::half_extent);
                OccupiedPoint::new(from, radius)?;
                OccupiedPoint::new(building.pos, radius)?;
                pipes.push(PipeFootprint {
                    from,
                    to: building.pos,
                    radius,
                });
            }
        }
        Some(Self { points, pipes })
    }
    fn clear(&self, pos: DVec3, clearance: f64, reference_radius: f64) -> bool {
        self.points
            .iter()
            .all(|p| p.clear(pos, clearance, reference_radius))
            && self
                .pipes
                .iter()
                .all(|p| p.clear(pos, clearance, reference_radius))
    }
}

/// Deterministic host-owned search. Request is merely a preferred coordinate;
/// try closest tested free points in range, using the existing E109 support
/// check and exactly the pose which will actually be replicated. No second
/// shop/ledger, no movement or paid spawn until every precondition passes.
fn find_parking(
    b: &Balancing,
    key: &str,
    buyer: &PlayerState,
    requested: DVec3,
    grid: &PlanetGrid,
    contact: Option<&VolumeContact<'_>>,
    base: Option<&HomeBase>,
    occupancy: &Occupancy,
) -> Option<(DVec3, DVec3)> {
    let radius = grid.radius();
    let from = buyer.pose.pos.try_normalize()?;
    let wish = requested.try_normalize()?;
    let config = settings(b, key)?;
    let spec = if let Some(contact) = contact {
        Some(
            contact
                .profile()
                .strata
                .fahrwerk
                .robot(key, config.breite_m)?,
        )
    } else {
        None
    };
    let envelope = robot_radius(config, spec.as_ref())?;
    let reach = b.bewegung.interaktion_m.min(radius * std::f64::consts::PI);
    if !reach.is_finite() || reach <= 0.0 || radius <= 0.0 {
        return None;
    }
    let near = envelope + b.homebase.collision_radius_m;
    // A very large configured robot may not fit anywhere in reach.
    if near > reach {
        return None;
    }
    let wanted = ground_distance(from, wish, radius);
    let heading = (wish - from * from.dot(wish))
        .try_normalize()
        .filter(|_| wanted > 1e-6)
        .unwrap_or_else(|| tangent(buyer.pose.look, from));
    let mut radii = vec![wanted.clamp(near, reach)];
    radii.extend(
        (0..PARKING_RADII).map(|i| near + (reach - near) * i as f64 / (PARKING_RADII - 1) as f64),
    );
    radii.sort_by(f64::total_cmp);
    radii.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    let mut candidates = Vec::with_capacity(radii.len() * PARKING_ANGLES);
    // Keep an exact eligible request first, not a numerically rounded
    // reconstruction; otherwise sample alternating clockwise/counterclockwise.
    if wanted >= near && wanted <= reach + 1e-6 {
        candidates.push((0.0, wish));
    }
    for distance in radii {
        let (sin, cos) = (distance / radius).sin_cos();
        for step in 0..PARKING_ANGLES {
            let side = if step % 2 == 0 { 1.0 } else { -1.0 };
            let angle =
                side * step.div_ceil(2) as f64 * std::f64::consts::TAU / PARKING_ANGLES as f64;
            let (side_sin, side_cos) = angle.sin_cos();
            let tangent = heading * side_cos + heading.cross(from) * side_sin;
            let dir = (from * cos + tangent * sin).normalize();
            candidates.push((ground_distance(wish, dir, radius), dir));
        }
    }
    // Stable sort preserves the fixed angular order for exact ties.
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    candidates.into_iter().find_map(|(_, dir)| {
        let spot = dir * radius;
        if ground_distance(from, dir, radius) > reach + 1e-6
            || base.is_some_and(|b| b.reserves_surface(spot, envelope))
            || !occupancy.clear(spot, envelope, radius)
        {
            return None;
        }
        let forward = tangent(buyer.pose.look, dir);
        let pos = match (contact, spec.as_ref()) {
            (Some(contact), Some(spec)) => parking_pose(contact, spec, dir, forward)?,
            (None, None) => spot,
            _ => return None,
        };
        // Second clearance check at the *actual* signed support radius,
        // including both old bots and any vehicles/buildings placed this tick.
        occupancy
            .clear(pos, envelope, radius)
            .then_some((pos, forward))
    })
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
    base: Option<Res<HomeBase>>,
    fleet: Res<Fleet>,
    buildings: Res<Buildings>,
    mut feedback: Option<ResMut<PurchaseFeedback>>,
    dispatch: Option<Res<super::dispatch::DispatchAuthorization>>,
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
                    let id = RobotId(robots.next);
                    let next = robots
                        .next
                        .checked_add(1)
                        .ok_or("Keine Roboternummer frei")?;
                    if robots.all.contains_key(&id) {
                        return Err("Roboternummer bereits vergeben");
                    }
                    let occupancy = Occupancy::gather(
                        &b,
                        &players,
                        &robots,
                        &fleet,
                        &buildings,
                        terrain.as_ref(),
                    )
                    .ok_or("Vorhandener Stellplatz ungültig")?;
                    let (pos, forward) = find_parking(
                        &b,
                        &item.key,
                        p,
                        up,
                        &grid,
                        terrain.as_ref(),
                        base.as_deref(),
                        &occupancy,
                    )
                    .ok_or(NO_PARKING)?;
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
                let remote = dispatch.as_deref().is_some_and(|d| {
                    d.permits(
                        a.order(),
                        super::dispatch::DispatchUnit::Robot(*robot),
                        *hex,
                    )
                });
                // The exact generated E211 assignment may come from the orbit
                // rather than the player's on-foot hex. A connected player and
                // real unfinished target are still mandatory. Only the exact
                // earlier accepted job's safety-stop may survive disconnect.
                let allowed = match hex {
                    Some(h) => p.is_some_and(|p| {
                        may_assign(&grid, &ice, p.pose.pos, *h)
                            || (remote && (h.0 as usize) < grid.len() && !ice.is_complete(*h))
                    }),
                    None => p.is_some() || remote,
                };
                if !allowed || !robots.all.get(robot).is_some_and(|r| r.hex != *hex) {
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
    mut contacts: ResMut<RobotContacts>,
    epoch: Option<Res<SnapshotEpoch>>,
    research: Option<Res<crate::economy::research::ResearchState>>,
    base:Option<Res<HomeBase>>,
    station_goals:Option<Res<crate::game::station_runtime::StationRobotGoals>>,
    mut hits: ResMut<TickHits>,
) {
    let terrain = VolumeContact::new(&grid, Some(&ice));
    contacts.sync_context(terrain.as_ref(), epoch.as_deref().map(|e| e.0));
    contacts
        .parked
        .retain(|id, _| robots.all.get(id).is_some_and(|r| r.hex.is_none()));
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
        let current = &robots.all[&id];
        let Some(s) = settings(&b, &current.key) else {
            continue;
        };
        if current.hex.is_none() {
            if let Some(c) = &terrain {
                // A verified paid Hangar motion goal is an ordinary no-work
                // movement request for the EXISTING idle robot. The exact
                // E109 sweep owns every accepted metre; never set goal pose.
                if let Some((goal,goal_forward))=station_goals.as_deref().and_then(|g|
                    g.for_robot(epoch.as_deref().map(|e|e.0),id)) {
                    if let (Some(spec),Some(hull))=(c.profile().strata.fahrwerk.robot(&current.key,s.breite_m),StationHull::robot(&current.key,s.breite_m)) {
                        contacts.parked.remove(&id);
                        let current=current.clone();
                        let up=current.pos.normalize();
                        let distance=ground_distance(up,goal,grid.radius());
                        let step=(s.tempo_m_pro_s*dt).min(distance);
                        let (wanted,heading)=if distance<=0.06 {
                            (current.pos,tangent(goal_forward,up))
                        } else {
                            let f=goal.reject_from_normalized(up).normalize_or(current.forward);
                            let (sin,cos)=(step/grid.radius()).sin_cos();
                            let d=(up*cos+f*sin).normalize();
                            (d*current.pos.length(),(f*cos-up*sin).normalize())
                        };
                        let station=station_robot_contact(c,base.as_deref(),current.pos,&spec,hull);
                        let accepted=traverse_ground(&station,&spec,current.pos,current.forward,wanted,heading,dt,
                            c.profile().strata.fahrwerk.absinken_m_pro_s);
                        update_robot_pose(&mut robots,&current,accepted.pos,accepted.forward,false);
                        continue;
                    }
                }
                if let (Some(spec),Some(hull))=(c.profile().strata.fahrwerk.robot(&current.key,s.breite_m),StationHull::robot(&current.key,s.breite_m)){
                    let station=station_robot_contact(c,base.as_deref(),current.pos,&spec,hull);
                    if station.near(current.pos,spec.half_extent()){
                        contacts.parked.remove(&id);
                        let current=current.clone();
                        let accepted=traverse_ground(&station,&spec,current.pos,current.forward,
                            current.pos,current.forward,dt,c.profile().strata.fahrwerk.absinken_m_pro_s);
                        let stable=same_resting_pose(&current,&accepted);
                        let (pos,forward)=if stable{(current.pos,current.forward)}else{(accepted.pos,accepted.forward)};
                        update_robot_pose(&mut robots,&current,pos,forward,false);
                        continue;
                    }
                }
                // No clone, plane fit, Transform work or mutable Robots
                // access while the *actual* resting footprint is unchanged.
                if !current.working
                    && contacts.parked.get(&id).is_some_and(|cached| {
                        cached.pose.matches(current, s.breite_m) && reads_current(c, &cached.reads)
                    })
                {
                    continue;
                }
                contacts.parked.remove(&id);
                if let Some(spec) = c.profile().strata.fahrwerk.robot(&current.key, s.breite_m) {
                    let current = current.clone();
                    let traced = TracedSupport::new(c);
                    #[cfg(test)]
                    {
                        *contacts.parked_solves.entry(id).or_default() += 1;
                    }
                    let a = traverse_ground(
                        &traced,
                        &spec,
                        current.pos,
                        current.forward,
                        current.pos,
                        current.forward,
                        dt,
                        c.profile().strata.fahrwerk.absinken_m_pro_s,
                    );
                    let stable = same_resting_pose(&current, &a);
                    if stable {
                        if let Some(reads) = traced.finish() {
                            contacts.parked.insert(
                                id,
                                ParkedSupport {
                                    pose: SupportPose::new(&current, s.breite_m),
                                    reads,
                                },
                            );
                        }
                    }
                    let (pos, forward) = if stable {
                        (current.pos, current.forward)
                    } else {
                        (a.pos, a.forward)
                    };
                    update_robot_pose(&mut robots, &current, pos, forward, false);
                }
            }
            continue;
        }
        // Assignment/movement immediately invalidates the resting cache.
        contacts.parked.remove(&id);
        let current = current.clone();
        let hex = current.hex.unwrap();
        let spec = terrain
            .as_ref()
            .and_then(|c| c.profile().strata.fahrwerk.robot(&current.key, s.breite_m));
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
        // Robotics improves repositioning on actual non-work route legs.
        // Working speed, heat per worked metre, support checks and settling
        // remain exact; no bonus on parked/idle bots or legacy surface worlds.
        let route_speed = if !work && terrain.is_some() {
            crate::economy::research::checked_scale(
                s.tempo_m_pro_s,
                crate::economy::research::ResearchEffects::from_state(research.as_deref())
                    .autonomous_route_efficiency,
                "Roboter-Verlegeweg",
            )
        } else {
            s.tempo_m_pro_s
        };
        let step = (route_speed * dt).min(distance);
        if step <= f64::EPSILON {
            if let (Some(c), Some(spec)) = (&terrain, &spec) {
                let Some(hull)=StationHull::robot(&current.key,s.breite_m)else{continue;};
                let station=station_robot_contact(c,base.as_deref(),current.pos,spec,hull);
                let a = traverse_ground(
                    &station,
                    spec,
                    current.pos,
                    current.forward,
                    current.pos,
                    current.forward,
                    dt,
                    c.profile().strata.fahrwerk.absinken_m_pro_s,
                );
                update_robot_pose(&mut robots, &current, a.pos, a.forward, false);
            } else {
                update_robot_pose(&mut robots, &current, current.pos, current.forward, work);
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
            let Some(hull)=StationHull::robot(&current.key,s.breite_m)else{continue;};
            let station=station_robot_contact(c,base.as_deref(),current.pos,spec,hull);
            let accepted = traverse_ground(
                &station,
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
            station.set_contact_reference(accepted.pos,accepted.normal,spec);
            // Paid deck supports travel, not the existing ice-work route.
            working = work && accepted.supported && worked_step > f64::EPSILON
                && !station.has_platform_support(final_pos,final_forward,spec);
            if accepted.blocked.is_some_and(|r| r != BlockReason::Settling) {
                if let Some(around) = detour_surface(c,&station,spec,final_pos,final_forward,aim) {
                    route.set_detour(around);
                } else {
                    route.retry_later();
                }
            }
        }
        update_robot_pose(&mut robots, &current, final_pos, final_forward, working);
        if working {
            let end = final_pos.normalize();
            match ice
                .volume()
                .map(|v| thermal::robot_hit(&v.profile, &current.key, s.breite_m * worked_step))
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
    mut contacts: ResMut<RobotContacts>,
    roots: Query<Entity, With<Visual>>,
) {
    routes.0.clear();
    *contacts = RobotContacts::default();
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
fn robot_rotation(
    robot: &Robot,
    b: &Balancing,
    terrain: Option<&VolumeContact<'_>>,
    contacts: &mut RobotContacts,
) -> Quat {
    let from_up = |up| {
        Transform::default()
            .looking_to(tangent(robot.forward, up).as_vec3(), up.as_vec3())
            .rotation
    };
    if let Some(c) = terrain {
        if let Some(config) = settings(b, &robot.key) {
            if let Some(cached) = contacts.visual.get(&robot.id) {
                if cached.pose.matches(robot, config.breite_m) && reads_current(c, &cached.reads) {
                    return cached.rotation;
                }
            }
            contacts.visual.remove(&robot.id);
            if let Some(spec) = c
                .profile()
                .strata
                .fahrwerk
                .robot(&robot.key, config.breite_m)
            {
                let traced = TracedSupport::new(c);
                #[cfg(test)]
                {
                    *contacts.visual_solves.entry(robot.id).or_default() += 1;
                }
                if let Some(frame) = support_frame(&traced, &spec, robot.pos, robot.forward) {
                    let rotation = from_up(frame.normal);
                    if let Some(reads) = traced.finish() {
                        contacts.visual.insert(
                            robot.id,
                            VisualSupport {
                                pose: SupportPose::new(robot, config.breite_m),
                                reads,
                                rotation,
                            },
                        );
                    }
                    return rotation;
                }
            }
        }
    }
    from_up(robot.pos.normalize())
}
fn robot_rotation_station(
    r:&Robot,b:&Balancing,terrain:Option<&VolumeContact<'_>>,home:Option<&HomeBase>,contacts:&mut RobotContacts
)->Quat{
    if let Some(c)=terrain{
        if let Some(s)=settings(b,&r.key){
            if let (Some(spec),Some(hull))=(c.profile().strata.fahrwerk.robot(&r.key,s.breite_m),StationHull::robot(&r.key,s.breite_m)){
                let station=station_robot_contact(c,home,r.pos,&spec,hull);
                if station.near(r.pos,spec.half_extent()){
                    contacts.visual.remove(&r.id);
                    let normal=support_frame(&station,&spec,r.pos,r.forward).map_or_else(||r.pos.normalize(),|f|f.normal);
                    return Transform::default().looking_to(tangent(r.forward,normal).as_vec3(),normal.as_vec3()).rotation;
                }
            }
        }
    }
    robot_rotation(r,b,terrain,contacts)
}
fn render(
    mut commands: Commands,
    robots: Res<Robots>,
    b: Res<Balancing>,
    grid: Option<Res<PlanetGrid>>,
    ice: Option<Res<IceWorld>>,
    assets: Res<VisualAssets>,
    mut contacts: ResMut<RobotContacts>,
    epoch: Option<Res<SnapshotEpoch>>,
    base:Option<Res<HomeBase>>,
    mut roots: Query<(Entity, &Visual, &mut AbsolutePosition, &mut Transform)>,
    mut bars: Query<(&HeatBar, &mut Visibility)>,
) {
    let terrain = grid
        .as_deref()
        .and_then(|g| VolumeContact::new(g, ice.as_deref()));
    let context_changed = contacts.sync_context(terrain.as_ref(), epoch.as_deref().map(|e| e.0));
    let state_changed = robots.is_changed() || context_changed || b.is_changed();
    if terrain.is_none() && !state_changed {
        return;
    }
    let mut existing = BTreeSet::new();
    if state_changed {
        contacts.visual.retain(|id, _| robots.all.contains_key(id));
    }
    for (entity, id, mut pos, mut transform) in &mut roots {
        if let Some(r) = robots.all.get(&id.0) {
            if state_changed {
                existing.insert(id.0);
            }
            // Another bot changing its replicated pose must not refit a
            // stationary neighbour's support. Conversely real terrain-only
            // changes can rotate the display without changing Robots bytes.
            let rotation = robot_rotation_station(r,&b,terrain.as_ref(),base.as_deref(),&mut contacts);
            if pos.0 != r.pos {
                pos.0 = r.pos;
            }
            if transform.rotation != rotation {
                transform.rotation = rotation;
            }
        } else {
            commands.entity(entity).try_despawn();
        }
    }
    if !state_changed {
        return;
    }
    for (id, mut visible) in &mut bars {
        visible.set_if_neq(if robots.all.get(&id.0).is_some_and(|r| r.working) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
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
                Transform::from_rotation(robot_rotation_station(r,&b,terrain.as_ref(),base.as_deref(),&mut contacts)),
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
            .init_resource::<RobotContacts>()
            .add_systems(Startup, assets)
            .add_systems(RoundSetup, reset_round)
            // All Fleet/Buildings Systems purchases this tick are visible
            // before robot placement. Same authoritative tick, before work,
            // thaw and payout; no alternate guest path.
            .add_systems(
                FixedUpdate,
                (orders, move_robots).chain().in_set(SimSet::Tools),
            )
            .add_systems(FixedUpdate, stop_completed.in_set(SimSet::AfterThaw))
            .add_systems(Update, render.run_if(in_state(GameState::Playing)));
    }
}

#[cfg(test)]
mod placement_tests {
    use super::*;
    use crate::{
        session::{Replication, types::PlayerPose},
        shop::point_ahead,
        supply::placement::Building,
        vehicles::fleet::{Vehicle, VehicleKind},
    };
    use bevy::ecs::system::RunSystemOnce;

    fn registry() -> App {
        let mut a = App::new();
        // Same state registry keys and encoders as production plugins; no
        // renderer, transport, fake settlement or shared personal save file.
        a.replicate::<Robots>("roboter")
            .replicate::<Ledger>("konto")
            .replicate::<Fleet>("flotte")
            .replicate::<Buildings>("bauten")
            .replicate_transient::<PurchaseFeedback>("kauf_resultat");
        a
    }
    fn fixture(volume: bool) -> App {
        let b = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(b.welt.radius_m as f64, b.welt.hex_ziel_m2);
        let base = HomeBase::preview(&grid, &b.homebase);
        let ice = if volume {
            thermal::fixture_volume_ice(&b, &grid)
        } else {
            IceWorld::new(&grid, b.welt.abschluss_prozent)
        };
        // Genuine untouched starter plane, well beyond the station footprint
        // but inside the 40m flat corridor for all in-reach candidates.
        let up = if volume {
            thermal::fixture_work_direction(&ice, &grid, 26.0)
        } else {
            -base.anchor
        };
        let pose = PlayerPose {
            pos: up * grid.radius(),
            look: up.any_orthonormal_vector(),
        };
        let mut players = Players::default();
        players.join(PlayerId::HOST, pose);
        let mut a = registry();
        a.insert_resource(b)
            .insert_resource(grid)
            .insert_resource(base)
            .insert_resource(ice)
            .insert_resource(players)
            .init_resource::<Routes>()
            .init_resource::<TickActions>();
        a.world_mut().resource_mut::<Ledger>().money = 1_000_000.0;
        a
    }
    fn desired(a: &App, player: PlayerId) -> DVec3 {
        let w = a.world();
        point_ahead(
            &w.resource::<Players>().get(player).unwrap().pose,
            w.resource::<PlanetGrid>().radius(),
            w.resource::<Balancing>().bewegung.interaktion_m,
        )
    }
    fn buy(player: PlayerId, seq: u32, key: &str, at: DVec3) -> Action {
        Action {
            player,
            seq,
            kind: ActionKind::Buy {
                item: ItemKey {
                    category: Category::Roboter,
                    key: key.into(),
                },
                at,
            },
        }
    }
    fn tick(a: &mut App, actions: Vec<Action>) {
        a.world_mut().resource_mut::<TickActions>().0 = actions;
        a.world_mut().run_system_once(orders).unwrap();
    }
    fn check_all_pairwise(a: &App) {
        let w = a.world();
        let grid = w.resource::<PlanetGrid>();
        let r = grid.radius();
        let b = w.resource::<Balancing>();
        let robots = w.resource::<Robots>();
        for (i, one) in robots.all.values().enumerate() {
            assert!(one.pos.is_finite() && one.forward.is_finite());
            assert!(
                !w.resource::<HomeBase>()
                    .reserves_surface(one.pos, settings(b, &one.key).unwrap().breite_m)
            );
            assert!(one.hex.is_none() && !one.working);
            for two in robots.all.values().skip(i + 1) {
                let one_radius = settings(b, &one.key).unwrap().breite_m;
                let two_radius = settings(b, &two.key).unwrap().breite_m;
                let distance = ground_distance(
                    one.pos,
                    two.pos,
                    r.min(one.pos.length()).min(two.pos.length()),
                );
                assert!(
                    distance + 1e-8 >= one_radius + two_radius,
                    "colliding {:?}, {:?}: {distance}",
                    one.id,
                    two.id
                );
            }
        }
    }

    fn setup_contact_test(a: &mut App) {
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f64(1. / 30.));
        a.insert_resource(time)
            .insert_resource(SnapshotEpoch(1))
            .init_resource::<RobotContacts>()
            .init_resource::<TickHits>()
            .insert_resource(VisualAssets {
                cube: Handle::default(),
                dark: Handle::default(),
                teal: Handle::default(),
                light: Handle::default(),
            });
    }
    fn contact_tick(a: &mut App) {
        a.world_mut().resource_mut::<TickHits>().0.clear();
        a.world_mut().run_system_once(move_robots).unwrap();
        a.world_mut().run_system_once(render).unwrap();
    }
    fn e230_solver_counts(a: &App) -> (BTreeMap<RobotId, usize>, BTreeMap<RobotId, usize>) {
        let c = a.world().resource::<RobotContacts>();
        (c.parked_solves.clone(), c.visual_solves.clone())
    }
    fn replicated_robot_tick(a: &App) -> bevy::ecs::change_detection::Tick {
        let w = a.world();
        let state = w
            .resource::<Replication>()
            .0
            .iter()
            .find(|r| r.key == "roboter")
            .unwrap();
        (state.changed_at)(w)
    }
    fn actual_heat(a: &mut App, direction: DVec3, radius_m: f64, energy_uj: u64) {
        use crate::planet::excavation::VolumeHit;
        let thermal = thermal::ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj,
        };
        let h = VolumeHit {
            thermal,
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: direction,
                    radius_m,
                },
                max_area_m2: None,
                thermal: Some(thermal),
            },
        };
        a.world_mut().resource_scope(|w, mut ice: Mut<IceWorld>| {
            w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                let grid = w.resource::<PlanetGrid>();
                let b = w.resource::<Balancing>();
                ice.volume_mut()
                    .unwrap()
                    .process(grid, b, &mut ledger, &[h])
                    .unwrap();
            });
        });
    }
    fn cell_direction(grid: &PlanetGrid, cell: SupportCell) -> DVec3 {
        use crate::planet::patch::{CELL_M, PATCH_CELLS};
        use bevy::math::DVec2;
        let x = i32::from(cell.key.x) * PATCH_CELLS as i32 + i32::from(cell.x);
        let y = i32::from(cell.key.y) * PATCH_CELLS as i32 + i32::from(cell.y);
        grid.from_local(
            cell.key.hex,
            DVec2::new(f64::from(x) + 0.5, f64::from(y) + 0.5) * CELL_M,
        )
    }
    fn visual_poses(a: &mut App) -> BTreeMap<RobotId, (DVec3, Quat)> {
        let w = a.world_mut();
        let mut q = w.query::<(&Visual, &AbsolutePosition, &Transform)>();
        q.iter(w)
            .map(|(id, pos, tr)| (id.0, (pos.0, tr.rotation)))
            .collect()
    }
    fn replicate_real_terrain(host: &App, guest: &mut App) {
        let volume = host.world().resource::<IceWorld>().volume().unwrap();
        let depth = volume.excavation.depth();
        let tiles = depth
            .changed_keys()
            .map(|k| (k, depth.snapshot_patch(k)))
            .collect::<Vec<_>>();
        let fields = volume
            .excavation
            .field_ledgers()
            .map(|(h, f)| (h, f.clone()))
            .collect::<Vec<_>>();
        guest
            .world_mut()
            .resource_scope(|w, mut ice: Mut<IceWorld>| {
                let grid = w.resource::<PlanetGrid>();
                let v = ice.volume_mut().unwrap();
                let b = v.strata.baseline(grid, &v.relief);
                v.excavation
                    .install_replica_update(grid, &b, &v.rules, &tiles, &fields)
                    .unwrap();
                v.mark_received(
                    tiles.iter().map(|(k, _)| *k),
                    fields.iter().map(|(h, _)| *h),
                );
            });
    }

    #[test]
    fn e230_parked_support_only_refits_actual_changed_footprint_and_replicates() {
        use crate::net::systems::StateSender;
        use crate::planet::patch::PATCH_CELLS;
        let mut host = fixture(true);
        setup_contact_test(&mut host);
        // Eight genuinely paid/parked robots, separated around the actual
        // seed42 flat starter corridor. Each test buyer position is within
        // the original range and every purchase follows the real E231 path.
        for i in 0..8u32 {
            let pose = {
                let w = host.world();
                let g = w.resource::<PlanetGrid>();
                let anchor = w
                    .resource::<IceWorld>()
                    .volume()
                    .unwrap()
                    .relief
                    .start_direction();
                let x = anchor.any_orthonormal_vector();
                let y = anchor.cross(x);
                let angle = std::f64::consts::TAU * f64::from(i) / 8.;
                let heading = x * angle.cos() + y * angle.sin();
                let (sin, cos) = (26. / g.radius()).sin_cos();
                let up = (anchor * cos + heading * sin).normalize();
                PlayerPose {
                    pos: up * g.radius(),
                    look: up.any_orthonormal_vector(),
                }
            };
            host.world_mut()
                .resource_mut::<Players>()
                .get_mut(PlayerId::HOST)
                .unwrap()
                .pose = pose;
            let request = desired(&host, PlayerId::HOST);
            tick(
                &mut host,
                vec![buy(
                    PlayerId::HOST,
                    i + 1,
                    if i % 2 == 0 {
                        "kleiner_roboter"
                    } else {
                        "grosser_roboter"
                    },
                    request,
                )],
            );
            assert_eq!(host.world().resource::<Robots>().all.len(), i as usize + 1);
        }
        check_all_pairwise(&host);
        // All poses came from the actual support solver. Allow any first
        // necessary physical resettle before measuring ordinary idle ticks.
        for _ in 0..3 {
            contact_tick(&mut host);
        }
        assert_eq!(host.world().resource::<RobotContacts>().parked.len(), 8);
        assert_eq!(host.world().resource::<RobotContacts>().visual.len(), 8);
        let idle_counts = e230_solver_counts(&host);
        let idle_tick = replicated_robot_tick(&host);
        let idle_poses = visual_poses(&mut host);
        let mut sender = StateSender::default();
        let snapshot = sender.snapshot(host.world());
        for _ in 0..12 {
            contact_tick(&mut host);
            assert!(
                sender
                    .changes(host.world())
                    .iter()
                    .all(|b| b.key != "roboter")
            );
        }
        assert_eq!(
            e230_solver_counts(&host),
            idle_counts,
            "stationary bot/view must not refit any planes"
        );
        assert_eq!(
            replicated_robot_tick(&host),
            idle_tick,
            "no serialization-triggering Robots change tick"
        );
        assert_eq!(Replication::encode_all(host.world()), snapshot);
        assert_eq!(visual_poses(&mut host), idle_poses);

        let mut guest = fixture(true);
        setup_contact_test(&mut guest);
        Replication::apply(guest.world_mut(), &snapshot).unwrap();
        guest.world_mut().run_system_once(render).unwrap();
        assert_eq!(visual_poses(&mut guest), idle_poses);
        let guest_idle = e230_solver_counts(&guest).1;
        let id = RobotId(0);
        let (unrelated, rim, footprint_dir, footprint_radius) = {
            let w = host.world();
            let g = w.resource::<PlanetGrid>();
            let ice = w.resource::<IceWorld>();
            let volume = ice.volume().unwrap();
            let bot = &w.resource::<Robots>().all[&id];
            let c = w.resource::<RobotContacts>();
            let all = c
                .parked
                .values()
                .flat_map(|p| p.reads.keys().copied())
                .collect::<BTreeSet<_>>();
            let base = *c.parked[&id].reads.keys().next().unwrap();
            let baseline = volume.strata.baseline(g, &volume.relief);
            let other = (0..PATCH_CELLS as u8)
                .flat_map(|y| {
                    (0..PATCH_CELLS as u8).map(move |x| SupportCell {
                        key: base.key,
                        x,
                        y,
                    })
                })
                .find(|cell| {
                    if all.contains(cell) {
                        return false;
                    }
                    let d = cell_direction(g, *cell);
                    volume.excavation.sample_at(g, &baseline, d).is_ok_and(|s| {
                        s.key == cell.key
                            && s.x == cell.x
                            && s.y == cell.y
                            && s.remaining_m() == 0.06
                    })
                })
                .expect("same patch, different real support cell");
            let up = bot.pos.normalize();
            let forward = tangent(bot.forward, up);
            let right = forward.cross(up);
            let config = settings(w.resource::<Balancing>(), &bot.key).unwrap();
            let spec = volume
                .profile
                .strata
                .fahrwerk
                .robot(&bot.key, config.breite_m)
                .unwrap();
            let p = spec.aufstand_m[0];
            let d = (up * g.radius() + right * p[0] + forward * p[1]).normalize();
            let s = volume.excavation.sample_at(g, &baseline, d).unwrap();
            let rim = SupportCell {
                key: s.key,
                x: s.x,
                y: s.y,
            };
            assert!(
                c.parked[&id].reads.contains_key(&rim),
                "actual support rim must be a tracked dependency"
            );
            assert_ne!(rim, other);
            assert_eq!(s.remaining_m(), 0.06);
            (
                cell_direction(g, other),
                cell_direction(g, rim),
                up,
                spec.half_extent() + 0.1,
            )
        };
        let before_volume = host
            .world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .removed_m3();
        // An actual E97 edit in the same patch but beyond every sampled
        // load/clearance footprint must not invalidate even the adjacent bot.
        actual_heat(&mut host, unrelated, 0.010, 1_000_000_000_000);
        assert!(
            host.world()
                .resource::<IceWorld>()
                .volume()
                .unwrap()
                .removed_m3()
                > before_volume
        );
        contact_tick(&mut host);
        assert_eq!(e230_solver_counts(&host), idle_counts);
        assert_eq!(replicated_robot_tick(&host), idle_tick);
        replicate_real_terrain(&host, &mut guest);
        guest.world_mut().run_system_once(render).unwrap();
        assert_eq!(e230_solver_counts(&guest).1, guest_idle);

        // A real sub-mm heat deposit on the tracked rim changes the E94
        // residual but not the E97 solid. No false support invalidation or
        // payout/pose change is allowed for this non-geometric edit.
        let money_before_residual = host.world().resource::<Ledger>().earned;
        actual_heat(&mut host, rim, 0.010, 1);
        assert_eq!(
            host.world().resource::<Ledger>().earned,
            money_before_residual
        );
        {
            let w = host.world();
            let g = w.resource::<PlanetGrid>();
            let v = w.resource::<IceWorld>().volume().unwrap();
            let b = v.strata.baseline(g, &v.relief);
            let sample = v.excavation.sample_at(g, &b, rim).unwrap();
            assert_eq!(sample.cell.removed_mm, 0);
            assert!(sample.cell.residual_heat_uj > 0);
        }
        contact_tick(&mut host);
        assert_eq!(e230_solver_counts(&host), idle_counts);
        assert_eq!(replicated_robot_tick(&host), idle_tick);
        replicate_real_terrain(&host, &mut guest);
        guest.world_mut().run_system_once(render).unwrap();
        assert_eq!(e230_solver_counts(&guest).1, guest_idle);

        // The genuinely sampled outer support point changes, not merely a
        // field revision or center height. Guest sees local new tilt from
        // verified terrain data even before any robot pose delta is applied.
        actual_heat(&mut host, rim, 0.010, 1_000_000_000_000);
        replicate_real_terrain(&host, &mut guest);
        guest.world_mut().run_system_once(render).unwrap();
        let guest_rim = e230_solver_counts(&guest).1;
        for (&bot, &n) in &guest_idle {
            assert_eq!(guest_rim[&bot], n + usize::from(bot == id));
        }
        assert_ne!(
            visual_poses(&mut guest)[&id].1,
            idle_poses[&id].1,
            "actual support rim tilt must update despite unchanged Robots snapshot"
        );
        contact_tick(&mut host);
        let after_rim = e230_solver_counts(&host);
        for (&bot, &n) in &idle_counts.0 {
            assert_eq!(after_rim.0[&bot], n + usize::from(bot == id));
        }
        for (&bot, &n) in &idle_counts.1 {
            assert_eq!(after_rim.1[&bot], n + usize::from(bot == id));
        }

        // Clear all centre/rim supports using real E97, not a synthetic
        // height. The authoritative body must descend to real E109 support.
        let old_pos = host.world().resource::<Robots>().all[&id].pos;
        actual_heat(
            &mut host,
            footprint_dir,
            footprint_radius,
            1_000_000_000_000,
        );
        for _ in 0..6 {
            contact_tick(&mut host);
        }
        let new_pos = host.world().resource::<Robots>().all[&id].pos;
        assert!(
            old_pos.length() - new_pos.length() > 0.045,
            "robot must physically settle after actual support melts"
        );
        let w = host.world();
        let g = w.resource::<PlanetGrid>();
        let c = VolumeContact::new(g, Some(w.resource::<IceWorld>())).unwrap();
        let bot = &w.resource::<Robots>().all[&id];
        let spec = c
            .profile()
            .strata
            .fahrwerk
            .robot(
                &bot.key,
                settings(w.resource::<Balancing>(), &bot.key)
                    .unwrap()
                    .breite_m,
            )
            .unwrap();
        assert!(
            bot.pos
                .distance(parking_pose(&c, &spec, bot.pos.normalize(), bot.forward).unwrap())
                < 1e-7
        );
        let warmed = e230_solver_counts(&host);
        for (&bot, &n) in &idle_counts.0 {
            if bot != id {
                assert_eq!(warmed.0[&bot], n);
            }
        }
        for (&bot, &n) in &idle_counts.1 {
            if bot != id {
                assert_eq!(warmed.1[&bot], n);
            }
        }
        let confirmed = Replication::encode_all(host.world());
        let pose_after = visual_poses(&mut host);
        replicate_real_terrain(&host, &mut guest);
        Replication::apply(guest.world_mut(), &confirmed).unwrap();
        guest.world_mut().run_system_once(render).unwrap();
        assert_eq!(Replication::encode_all(guest.world()), confirmed);
        assert_eq!(visual_poses(&mut guest), pose_after);
        let before_rejoin = e230_solver_counts(&guest).1;
        guest.world_mut().resource_mut::<SnapshotEpoch>().0 += 1;
        guest.world_mut().run_system_once(render).unwrap();
        assert_eq!(visual_poses(&mut guest), pose_after);
        let after_rejoin = e230_solver_counts(&guest).1;
        assert!(before_rejoin.iter().all(|(k, n)| after_rejoin[k] == n + 1));

        // A live assignment must leave the parked cache immediately, then
        // a real unassign re-enters it only after authoritative settlement.
        let hex = host.world().resource::<PlanetGrid>().hex_at(new_pos);
        host.world_mut()
            .resource_mut::<Players>()
            .get_mut(PlayerId::HOST)
            .unwrap()
            .pose
            .pos = new_pos;
        tick(
            &mut host,
            vec![Action {
                player: PlayerId::HOST,
                seq: 90,
                kind: ActionKind::AssignRobot {
                    robot: id,
                    hex: Some(hex),
                },
            }],
        );
        assert_eq!(host.world().resource::<Robots>().all[&id].hex, Some(hex));
        contact_tick(&mut host);
        assert!(
            !host
                .world()
                .resource::<RobotContacts>()
                .parked
                .contains_key(&id)
        );
        tick(
            &mut host,
            vec![Action {
                player: PlayerId::HOST,
                seq: 91,
                kind: ActionKind::AssignRobot {
                    robot: id,
                    hex: None,
                },
            }],
        );
        for _ in 0..12 {
            contact_tick(&mut host);
        }
        assert!(
            host.world()
                .resource::<RobotContacts>()
                .parked
                .contains_key(&id)
        );
        let rest = e230_solver_counts(&host);
        contact_tick(&mut host);
        assert_eq!(e230_solver_counts(&host), rest);
        // Explicit new host snapshot epoch and support scale changes cannot
        // reuse a cached footprint from the previous geometry/configuration.
        host.world_mut().resource_mut::<SnapshotEpoch>().0 += 1;
        contact_tick(&mut host);
        let new_epoch = e230_solver_counts(&host);
        assert!(rest.0.iter().all(|(k, n)| new_epoch.0[k] == n + 1));
        host.world_mut()
            .resource_mut::<Balancing>()
            .automatisierung
            .kleiner_roboter
            .breite_m *= 1.01;
        contact_tick(&mut host);
        let scale = e230_solver_counts(&host);
        for (&bot, &n) in &new_epoch.0 {
            assert_eq!(scale.0[&bot], n + usize::from(bot.0 % 2 == 0));
        }
        eprintln!(
            "E230 actual eight parked robots 12 idle ticks: zero refits/Robots change ticks; same-patch non-support heat zero refits; real rim only Robot0, full support settle_m={:.9}; Host/Gast real E97+Robots replica pose equal, epoch/assignment/config invalidation verified",
            old_pos.length() - new_pos.length()
        );
    }

    #[test]
    fn e227_r4_robot_same_patch_neighbor_edit_invalidates_only_smooth_parked_trace() {
        use crate::planet::patch::{CELL_M, PATCH_CELLS};
        use bevy::math::DVec2;
        let mut a = fixture(true);
        let (robot, legacy, smooth, neighbor_dir, neighbor) = {
            let w = a.world();
            let g = w.resource::<PlanetGrid>();
            let c = VolumeContact::new(g, Some(w.resource::<IceWorld>())).unwrap();
            let key = "kleiner_roboter";
            let config = settings(w.resource::<Balancing>(), key).unwrap();
            let spec = c
                .profile()
                .strata
                .fahrwerk
                .robot(key, config.breite_m)
                .unwrap();
            // Actual flat starter support, no synthetic ContactFrame. Pick a
            // real pose whose exact sample coordinates include interior cell
            // quadrants (and therefore potential fan dependencies).
            let d = thermal::fixture_work_direction(w.resource::<IceWorld>(), g, 26.);
            let f = d.any_orthonormal_vector();
            let p = parking_pose(&c, &spec, d, f).expect("actual parked support");
            let robot = Robot {
                id: RobotId(77),
                key: key.into(),
                pos: p,
                forward: f,
                hex: None,
                working: false,
            };
            let legacy_trace = TracedSupport::with_smoothing(&c, false);
            let smooth_trace = TracedSupport::with_smoothing(&c, true);
            support_frame(&legacy_trace, &spec, p, f).unwrap();
            support_frame(&smooth_trace, &spec, p, f).unwrap();
            let legacy = legacy_trace.finish().unwrap();
            let smooth = smooth_trace.finish().unwrap();
            assert!(reads_current(&c, &legacy) && reads_current(&c, &smooth));
            let to_dir = |s: &SupportCell| {
                let x = i32::from(s.key.x) * PATCH_CELLS as i32 + i32::from(s.x);
                let y = i32::from(s.key.y) * PATCH_CELLS as i32 + i32::from(s.y);
                g.from_local(
                    s.key.hex,
                    DVec2::new(f64::from(x) + 0.5, f64::from(y) + 0.5) * CELL_M,
                )
            };
            let neighbor = *smooth
                .keys()
                .find(|s| {
                    !legacy.contains_key(*s)
                        && legacy.keys().any(|o| o.key == s.key)
                        && c.volume
                            .sample(g, to_dir(s))
                            .is_ok_and(|v| v.remaining_m > 0.)
                })
                .expect("neighbor-only cell in actual existing footprint patch");
            (robot, legacy, smooth, to_dir(&neighbor), neighbor)
        };
        let old_neighbor = smooth[&neighbor];
        // Real single-cell heat centered on the *neighbor only*, not a
        // mutation of the cache or an approximate whole-patch revision.
        actual_heat(&mut a, neighbor_dir, CELL_M * 0.19, 100_000_000);
        let w = a.world();
        let c =
            VolumeContact::new(w.resource::<PlanetGrid>(), Some(w.resource::<IceWorld>())).unwrap();
        assert_eq!(
            legacy.keys().filter(|s| s.key == neighbor.key).count() > 0,
            true
        );
        assert_ne!(
            c.volume
                .excavation
                .depth()
                .cell_at(neighbor.key, neighbor.x, neighbor.y)
                .unwrap()
                .removed_mm,
            old_neighbor
        );
        assert!(
            reads_current(&c, &legacy),
            "old exact footprint remains unchanged"
        );
        let cached = ParkedSupport {
            pose: SupportPose::new(
                &robot,
                settings(w.resource::<Balancing>(), &robot.key)
                    .unwrap()
                    .breite_m,
            ),
            reads: smooth,
        };
        assert!(
            !reads_current(&c, &cached.reads),
            "actual adjacent edit must invalidate R4 parked cache"
        );
        // The identical normal/terrain probe can refit and immediately
        // cache the new real local dependency stamps, not a forever-dirty
        // preview. No fake rendered support data enters the cache.
        let config = settings(w.resource::<Balancing>(), &robot.key).unwrap();
        let spec = c
            .profile()
            .strata
            .fahrwerk
            .robot(&robot.key, config.breite_m)
            .unwrap();
        let refit = TracedSupport::with_smoothing(&c, true);
        support_frame(&refit, &spec, robot.pos, robot.forward).unwrap();
        let updated = refit.finish().unwrap();
        assert!(reads_current(&c, &updated));
        assert_eq!(
            updated[&neighbor],
            c.volume
                .excavation
                .depth()
                .cell_at(neighbor.key, neighbor.x, neighbor.y)
                .unwrap()
                .removed_mm
        );
        println!(
            "E227-R4 real parked support: exact trace {} cells unchanged; actual neighboring edit invalidated {} fan-dependent cells, refit valid",
            legacy.len(),
            cached.reads.len()
        );
        // A later R9-opt-in trace depends on actual half-patch shoulder
        // sources beyond the old four-cell fan. Real ordinary E97 edit of
        // one such different cell must invalidate only broader certification.
        let (broader, far_neighbor, far_cell, far_before) = {
            let mut probe = TracedSupport::with_smoothing(&c, true);
            probe.shoulder = true;
            support_frame(&probe, &spec, robot.pos, robot.forward).unwrap();
            let broader = probe.finish().unwrap();
            assert!(!broader.shoulder_patches.is_empty());
            let baseline = c.volume.strata.baseline(c.grid, &c.volume.relief);
            // The real starter plane can be less than 10cm thick. A valid
            // dependency is any still-occupied, previously untraced cell
            // inside an actual surveyed support cell's cache halo. It does
            // not have to belong to an entirely untraced patch: R9 records
            // patch COW stamps while R4 records precise cell depths.
            let mut found = None;
            let mut found_other_patch = None;
            'outer: for cell in updated.keys() {
                let gx = i32::from(cell.key.x) * PATCH_CELLS as i32 + i32::from(cell.x);
                let gy = i32::from(cell.key.y) * PATCH_CELLS as i32 + i32::from(cell.y);
                for distance in [2, 3, 4, 8, 16, 24, 31] {
                    for (dx, dy) in [(-distance, 0), (distance, 0), (0, -distance), (0, distance)] {
                        let (x, y) = (gx + dx, gy + dy);
                        let q = c.grid.from_local(
                            cell.key.hex,
                            DVec2::new(f64::from(x) + 0.5, f64::from(y) + 0.5) * CELL_M,
                        );
                        let Ok(actual) = c.volume.excavation.sample_at(c.grid, &baseline, q) else {
                            continue;
                        };
                        let candidate = SupportCell { key: actual.key, x: actual.x, y: actual.y };
                        if actual.key.hex != cell.key.hex
                            || i32::from(actual.key.x) * PATCH_CELLS as i32 + i32::from(actual.x) != x
                            || i32::from(actual.key.y) * PATCH_CELLS as i32 + i32::from(actual.y) != y
                            || actual.remaining_m() <= 0.
                            || updated.contains_key(&candidate)
                            || !broader.shoulder_patches.contains_key(&actual.key)
                        {
                            continue;
                        }
                        let witness = (q, candidate, actual.cell.removed_mm);
                        found.get_or_insert(witness);
                        if !updated.keys().any(|old| old.key == actual.key) {
                            found_other_patch = Some(witness);
                            break 'outer;
                        }
                    }
                }
            }
            let (q, cell, before) = found_other_patch.or(found)
                .expect("actual occupied R9 cache-halo cell beyond all R4 trace cells");
            (broader, q, cell, before)
        };
        actual_heat(&mut a, far_neighbor, CELL_M * 0.19, 100_000_000);
        let w = a.world();
        let c =
            VolumeContact::new(w.resource::<PlanetGrid>(), Some(w.resource::<IceWorld>())).unwrap();
        assert_ne!(
            far_before,
            c.volume.excavation.depth().cell_at(far_cell.key, far_cell.x, far_cell.y)
                .unwrap().removed_mm,
            "real isolated heat actually changed the selected independent halo cell"
        );
        assert!(
            reads_current(&c, &updated),
            "original actual R4 trace unaffected by farther real cell edit"
        );
        assert!(
            !reads_current(&c, &broader),
            "actual R9 shoulder dependency patch edit must invalidate parked proof"
        );
        println!(
            "E227-R9 actual parked broader dependency: unchanged {} ordinary cells, {} exact COW patch stamps detect farther real edit",
            updated.len(),
            broader.shoulder_patches.len()
        );
    }

    #[test]
    fn e230_actual_deep_support_drop_keeps_settling_live_until_rest() {
        let mut a = fixture(true);
        setup_contact_test(&mut a);
        // Find an actual natural thick-ice support, not a fabricated floor,
        // using the same profile/parking solver. Test fixture only places
        // the bot on an already-confirmed support (E231 buy tested above).
        let (robot, extent, step, settle) = {
            let w = a.world();
            let g = w.resource::<PlanetGrid>();
            let c = VolumeContact::new(g, Some(w.resource::<IceWorld>())).unwrap();
            let key = "kleiner_roboter";
            let spec = c
                .profile()
                .strata
                .fahrwerk
                .robot(
                    key,
                    settings(w.resource::<Balancing>(), key).unwrap().breite_m,
                )
                .unwrap();
            let (pos, forward) = g
                .ids()
                .find_map(|h| {
                    let d = g.center(h);
                    let sample = c.volume.sample(g, d).ok()?;
                    if !(0.5..=4.0).contains(&sample.remaining_m)
                        || d.distance(c.volume.relief.start_direction()) * g.radius() < 120.
                    {
                        return None;
                    }
                    let f = d.any_orthonormal_vector();
                    let pos = parking_pose(&c, &spec, d, f)?;
                    let right = f.cross(d);
                    if !spec.aufstand_m.iter().all(|p| {
                        let q = (d * g.radius() + right * p[0] + f * p[1]).normalize();
                        c.volume.sample(g, q).is_ok_and(|s| s.remaining_m > 0.4)
                    }) {
                        return None;
                    }
                    Some((pos, f))
                })
                .expect("real natural thick, traversable support plateau");
            (
                Robot {
                    id: RobotId(0),
                    key: key.into(),
                    pos,
                    forward,
                    hex: None,
                    working: false,
                },
                spec.half_extent() + 0.1,
                spec.stufe_m,
                c.profile().strata.fahrwerk.absinken_m_pro_s,
            )
        };
        let original = robot.pos.length();
        a.world_mut()
            .resource_mut::<Robots>()
            .all
            .insert(robot.id, robot.clone());
        a.world_mut().resource_mut::<Robots>().next = 1;
        contact_tick(&mut a);
        assert!(
            a.world()
                .resource::<RobotContacts>()
                .parked
                .contains_key(&robot.id)
        );
        actual_heat(&mut a, robot.pos.normalize(), extent, 1_000_000_000_000);
        let target = {
            let w = a.world();
            let g = w.resource::<PlanetGrid>();
            let c = VolumeContact::new(g, Some(w.resource::<IceWorld>())).unwrap();
            let spec = c
                .profile()
                .strata
                .fahrwerk
                .robot(
                    &robot.key,
                    settings(w.resource::<Balancing>(), &robot.key)
                        .unwrap()
                        .breite_m,
                )
                .unwrap();
            support_frame(&c, &spec, robot.pos, robot.forward)
                .unwrap()
                .radius_m
                + spec.abstand_m
        };
        assert!(
            original - target > step + settle / 30.,
            "actual thick layer must require multiple settling ticks"
        );
        contact_tick(&mut a);
        let first = a.world().resource::<Robots>().all[&robot.id].pos.length();
        assert!(
            ((original - first) - settle / 30.).abs() < 1e-7,
            "no hidden teleport through deep real support"
        );
        assert!(
            !a.world()
                .resource::<RobotContacts>()
                .parked
                .contains_key(&robot.id)
        );
        let mut last = first;
        let max_ticks = ((original - target) / settle * 30.).ceil() as usize + 4;
        for _ in 0..max_ticks {
            contact_tick(&mut a);
            let now = a.world().resource::<Robots>().all[&robot.id].pos.length();
            assert!(now <= last + 1e-7 && now >= target - 1e-7);
            if last - target > step + 1e-7 {
                assert!((last - now - settle / 30.).abs() < 1e-7);
            }
            last = now;
            if a.world()
                .resource::<RobotContacts>()
                .parked
                .contains_key(&robot.id)
            {
                break;
            }
        }
        assert!(
            (last - target).abs() < 1e-7
                && a.world()
                    .resource::<RobotContacts>()
                    .parked
                    .contains_key(&robot.id)
        );
        let counts = e230_solver_counts(&a);
        let tick = replicated_robot_tick(&a);
        contact_tick(&mut a);
        assert_eq!(e230_solver_counts(&a), counts);
        assert_eq!(replicated_robot_tick(&a), tick);
        eprintln!(
            "E230 actual natural deep support drop_m={:.9} first_step_m={:.9} no cache during settling",
            original - target,
            original - first
        );
    }

    #[test]
    fn e231_two_ordinary_same_pose_volume_buys_are_distinct_paid_and_replicated() {
        let mut host = fixture(true);
        let requested = desired(&host, PlayerId::HOST);
        let original_pose = host
            .world()
            .resource::<Players>()
            .get(PlayerId::HOST)
            .unwrap()
            .pose;
        let price = host
            .world()
            .resource::<Balancing>()
            .automatisierung
            .kleiner_roboter
            .preis;
        let money = host.world().resource::<Ledger>().money;
        let first = buy(PlayerId::HOST, 1, "kleiner_roboter", requested);
        let second = buy(PlayerId::HOST, 2, "kleiner_roboter", requested);
        tick(&mut host, vec![first.clone()]);
        let first_pos = host.world().resource::<Robots>().all[&RobotId(0)].pos;
        // Byte-identical shop wish because player has not moved at all.
        assert_eq!(desired(&host, PlayerId::HOST), requested);
        tick(&mut host, vec![second.clone(), first]);
        let w = host.world();
        assert_eq!(w.resource::<Robots>().next, 2);
        assert_eq!(w.resource::<Robots>().all.len(), 2);
        assert_eq!(w.resource::<Ledger>().money, money - 2. * price);
        assert_eq!(w.resource::<Robots>().all[&RobotId(0)].pos, first_pos);
        assert_ne!(w.resource::<Robots>().all[&RobotId(1)].pos, first_pos);
        assert_eq!(
            w.resource::<Players>().get(PlayerId::HOST).unwrap().pose,
            original_pose
        );
        let receipt = &w.resource::<PurchaseFeedback>().0[&PlayerId::HOST];
        assert_eq!(receipt.seq, 2);
        assert!(receipt.reason.is_none());
        let b = w.resource::<Balancing>();
        let grid = w.resource::<PlanetGrid>();
        let ice = w.resource::<IceWorld>();
        let terrain = VolumeContact::new(grid, Some(ice)).unwrap();
        for bot in w.resource::<Robots>().all.values() {
            let config = settings(b, &bot.key).unwrap();
            let spec = terrain
                .profile()
                .strata
                .fahrwerk
                .robot(&bot.key, config.breite_m)
                .unwrap();
            assert!(
                ground_distance(bot.pos, original_pose.pos, grid.radius())
                    <= b.bewegung.interaktion_m + 1e-6
            );
            let actual = parking_pose(&terrain, &spec, bot.pos.normalize(), bot.forward)
                .expect("actual E109 support");
            assert!(
                bot.pos.distance(actual) < 1e-7,
                "parked pose must match actual signed support"
            );
        }
        check_all_pairwise(&host);

        // A guest and a fresh rejoin world receive actual encoded authoritative
        // state, not an independently recomputed parking choice. Save payload
        // continues using the unchanged persistent keys; receipts are transient.
        let snapshot = Replication::encode_all(host.world());
        let persisted = Replication::encode_persistent(host.world());
        let mut guest = registry();
        Replication::apply(guest.world_mut(), &snapshot).unwrap();
        assert_eq!(Replication::encode_all(guest.world()), snapshot);
        let mut rejoin = registry();
        Replication::apply(rejoin.world_mut(), &snapshot).unwrap();
        assert_eq!(Replication::encode_all(rejoin.world()), snapshot);
        let mut loaded = registry();
        Replication::apply(loaded.world_mut(), &persisted).unwrap();
        assert_eq!(Replication::encode_persistent(loaded.world()), persisted);
        assert!(loaded.world().resource::<PurchaseFeedback>().0.is_empty());
        // Replay of the already booked second request is never another buy.
        tick(&mut host, vec![second]);
        assert_eq!(Replication::encode_all(host.world()), snapshot);
    }

    #[test]
    fn e231_real_buys_fill_legacy_space_then_fail_without_booking_or_number() {
        let mut a = fixture(false);
        let requested = desired(&a, PlayerId::HOST);
        let price = a
            .world()
            .resource::<Balancing>()
            .automatisierung
            .grosser_roboter
            .preis;
        let original_money = a.world().resource::<Ledger>().money;
        let mut rejected = false;
        // Fill only through real Host buy Actions. At least two large robots
        // must fit; eventually the bounded six-metre disk is genuinely full.
        for seq in 1..=12u32 {
            let before = Replication::encode_persistent(a.world());
            let count = a.world().resource::<Robots>().all.len();
            tick(
                &mut a,
                vec![buy(PlayerId::HOST, seq, "grosser_roboter", requested)],
            );
            let w = a.world();
            let receipt = &w.resource::<PurchaseFeedback>().0[&PlayerId::HOST];
            assert_eq!(receipt.seq, seq);
            if let Some(reason) = receipt.reason.as_deref() {
                assert_eq!(reason, NO_PARKING);
                assert!(
                    count >= 2,
                    "two ordinary same-pose large purchases should fit"
                );
                assert_eq!(
                    Replication::encode_persistent(w),
                    before,
                    "failed purchase must not change balance/robot IDs"
                );
                rejected = true;
                break;
            }
            assert_eq!(w.resource::<Robots>().all.len(), count + 1);
            assert_eq!(w.resource::<Robots>().next as usize, count + 1);
            assert_eq!(
                w.resource::<Ledger>().money,
                original_money - (count + 1) as f64 * price
            );
            check_all_pairwise(&a);
        }
        assert!(
            rejected,
            "packing the tested disk must eventually exhaust space"
        );

        // Actual base envelope, not an arbitrary artificial no-spawn radius.
        let mut blocked = fixture(false);
        let pos = {
            let w = blocked.world();
            w.resource::<HomeBase>().anchor * w.resource::<PlanetGrid>().radius()
        };
        {
            let mut players = blocked.world_mut().resource_mut::<Players>();
            let p = players.get_mut(PlayerId::HOST).unwrap();
            p.pose = PlayerPose {
                pos,
                look: pos.normalize().any_orthonormal_vector(),
            };
        }
        let wish = desired(&blocked, PlayerId::HOST);
        let before = Replication::encode_persistent(blocked.world());
        tick(
            &mut blocked,
            vec![buy(PlayerId::HOST, 1, "grosser_roboter", wish)],
        );
        assert_eq!(Replication::encode_persistent(blocked.world()), before);
        assert_eq!(
            blocked.world().resource::<PurchaseFeedback>().0[&PlayerId::HOST]
                .reason
                .as_deref(),
            Some(NO_PARKING)
        );
    }

    #[test]
    fn e231_simultaneous_host_guest_avoid_fleet_building_pipe_and_preserve_host_receipts() {
        let mut a = fixture(false);
        let wish = desired(&a, PlayerId::HOST);
        let (r, pose) = {
            let w = a.world();
            (
                w.resource::<PlanetGrid>().radius(),
                w.resource::<Players>().get(PlayerId::HOST).unwrap().pose,
            )
        };
        // A parked vehicle on the requested point, with a pre-existing
        // transverse pipe between buyer and car. Its physical source/end
        // points and the car are distinct (no pre-existing model overlap).
        // Isolate occupancy from their tested purchase/foundation rules.
        let up = wish.normalize();
        let pipe_center = point_ahead(&pose, r, 2.0).normalize();
        let side = tangent(pose.pos.cross(wish), pipe_center);
        let around = |distance: f64| {
            let (sin, cos) = (distance / r).sin_cos();
            (pipe_center * cos + side * sin).normalize() * r
        };
        let from = around(4.);
        let to = around(-4.);
        let car = Vehicle {
            id: VehicleId(0),
            kind: VehicleKind::GKlasse,
            pos: wish,
            last_pos: wish,
            forward: tangent(pose.look, up),
            speed: 0.,
            breite_stufe: 0,
            tempo_stufe: 0,
            driver: None,
            intent: DriveIntent::default(),
            energy: 0.,
            working: false,
            flying: false,
        };
        {
            let w = a.world_mut();
            let mut fleet = w.resource_mut::<Fleet>();
            fleet.all.insert(car.id, car);
            fleet.next = 1;
            let mut buildings = w.resource_mut::<Buildings>();
            buildings.all.insert(
                BuildingId(0),
                Building {
                    id: BuildingId(0),
                    kind: BuildKind::Gasanschluss {
                        field: GasFieldId(0),
                    },
                    pos: from,
                    heading: tangent(pose.look, from.normalize()),
                },
            );
            buildings.all.insert(
                BuildingId(1),
                Building {
                    id: BuildingId(1),
                    kind: BuildKind::Pipeline {
                        from: BuildingId(0),
                    },
                    pos: to,
                    heading: tangent(pose.look, to.normalize()),
                },
            );
            buildings.next = 2;
            // Host and Guest also both occupy the purchase origin.
            w.resource_mut::<Players>().join(PlayerId::GUEST, pose);
        }
        let price = a
            .world()
            .resource::<Balancing>()
            .automatisierung
            .kleiner_roboter
            .preis;
        let money = a.world().resource::<Ledger>().money;
        tick(
            &mut a,
            vec![
                buy(PlayerId::HOST, 1, "kleiner_roboter", wish),
                buy(PlayerId::GUEST, 1, "kleiner_roboter", wish),
            ],
        );
        let w = a.world();
        assert_eq!(w.resource::<Robots>().all.len(), 2);
        assert_eq!(w.resource::<Ledger>().money, money - 2. * price);
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            assert!(w.resource::<PurchaseFeedback>().0[&id].reason.is_none());
        }
        let b = w.resource::<Balancing>();
        let radius = b.automatisierung.kleiner_roboter.breite_m;
        // Independent source checks: car hull, both built objects, and
        // every point between them (not just endpoint distances).
        for bot in w.resource::<Robots>().all.values() {
            assert!(
                ground_distance(wish, bot.pos, r) >= radius + VehicleKind::GKlasse.hull_radius_m()
            );
            assert!(ground_distance(from, bot.pos, r) >= radius + b.versorgung.bauabstand_m * 0.5);
            assert!(ground_distance(to, bot.pos, r) >= radius + b.versorgung.bauabstand_m * 0.5);
            for i in 0..=32 {
                let pipe = crate::supply::placement::great_circle(from, to, i as f64 / 32.);
                assert!(
                    ground_distance(pipe, bot.pos, r) + 1e-8
                        >= radius + b.versorgung.bauabstand_m * 0.5
                );
            }
            assert!(ground_distance(pose.pos, bot.pos, r) <= b.bewegung.interaktion_m + 1e-6);
        }
        check_all_pairwise(&a);
        let snapshot = Replication::encode_all(a.world());
        let mut fresh_guest = registry();
        Replication::apply(fresh_guest.world_mut(), &snapshot).unwrap();
        assert_eq!(Replication::encode_all(fresh_guest.world()), snapshot);
    }
}

#[cfg(test)]
mod volume_producer_tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    #[test]
    fn e128_robotics_real_detour_transit_more_distance_without_extra_heat() {
        use crate::economy::research::{ResearchNode, ResearchTrack, fixture_research};
        let run = |research: Option<crate::economy::research::ResearchState>| {
            let b = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
            let grid = PlanetGrid::new(f64::from(b.welt.radius_m), b.welt.hex_ziel_m2);
            let r = grid.radius();
            let mut ice = thermal::fixture_volume_ice(&b, &grid);
            let mut profile = ice.volume().unwrap().profile.clone();
            profile.strata.relief.start_korridor_radius_m = 250.;
            let home = HomeBase::preview(&grid, &b.homebase);
            ice.install_volume(
                crate::planet::volume_round::VolumeRound::new(profile, &grid, &home).unwrap(),
            );
            let up = thermal::fixture_work_direction(&ice, &grid, 26.);
            let heading = up.any_orthonormal_vector();
            let target = crate::tools::use_tool::travel(up, heading, 15., r);
            let key = "kleiner_roboter";
            let config = settings(&b, key).unwrap();
            let width = config.breite_m;
            let terrain = VolumeContact::new(&grid, Some(&ice)).unwrap();
            let spec = terrain.profile().strata.fahrwerk.robot(key, width).unwrap();
            let support = support_frame(&terrain, &spec, up * r, heading).unwrap();
            let pos = up * (support.radius_m + spec.abstand_m);
            let id = RobotId(0);
            let hex = grid.hex_at(target);
            let mut robots = Robots::default();
            robots.all.insert(
                id,
                Robot {
                    id,
                    key: key.into(),
                    pos,
                    forward: heading,
                    hex: Some(hex),
                    working: false,
                },
            );
            let mut routes = Routes::default();
            let mut route = SweepRoute::new(hex, width);
            route.set_detour(target);
            routes.0.insert(id, route);
            let mut time = Time::<()>::default();
            time.advance_by(std::time::Duration::from_millis(100));
            let mut w = World::new();
            w.insert_resource(b);
            w.insert_resource(grid);
            w.insert_resource(ice);
            w.insert_resource(robots);
            w.insert_resource(routes);
            w.insert_resource(time);
            w.init_resource::<RobotContacts>();
            w.init_resource::<TickHits>();
            if let Some(state) = research {
                w.insert_resource(state);
            }
            w.run_system_once(move_robots).unwrap();
            let bot = &w.resource::<Robots>().all[&id];
            assert!(!bot.working);
            assert!(w.resource::<TickHits>().0.is_empty());
            let distance = ground_distance(pos, bot.pos, r);
            assert!(distance > 0., "real accepted support must move on detour");
            // Parked bots do not travel or emit heat on this same flat support.
            let after = bot.pos;
            w.resource_mut::<Robots>().all.get_mut(&id).unwrap().hex = None;
            w.run_system_once(move_robots).unwrap();
            assert!(ground_distance(after, w.resource::<Robots>().all[&id].pos, r) < 1e-9);
            assert!(w.resource::<TickHits>().0.is_empty());
            distance
        };
        let old = run(None);
        let zero = run(Some(fixture_research(&[])));
        let state = fixture_research(&[
            ResearchNode::new(ResearchTrack::Engineering, 1),
            ResearchNode::new(ResearchTrack::Robotics, 1),
        ]);
        let factor = state.effects().autonomous_route_efficiency;
        let upgraded = run(Some(state));
        assert_eq!(old.to_bits(), zero.to_bits());
        assert!(upgraded > old);
        assert!((upgraded / old - factor).abs() < 1e-4);
        println!(
            "E128 actual supported robot route transit: {old:.9}m -> {upgraded:.9}m, no extra heat"
        );
    }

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
        w.init_resource::<RobotContacts>();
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
