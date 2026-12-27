//! E211: bounded strategy dispatch over actual E109 contact and the existing
//! E57/automation action owners. Never writes a Robot, Fleet, terrain, wallet,
//! driver, vehicle intent or camera. Only the authenticated host inserts the
//! precisely authorized normal AssignRobot/AssignDriver into this tick batch.
use crate::{
    automation::{drivers::Helpers, robots::Robots},
    balancing::Balancing,
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        strategy_camera::{Output, Stage},
        surface_query::{DepthSurface, RadialSurface, raycast},
    },
    session::{
        GameState, Players, ReplicateAppExt, Role, RoundSetup, SimSet, SnapshotEpoch, TICK_HZ,
        TickActions, types::*,
    },
    vehicles::{
        fleet::{Driver, Fleet, VehicleKind},
        terrain_contact::{
            BlockReason, ContactSpec, ContactSurface, VolumeContact, detour, parking_pose,
            traverse_ground, traverse_vehicle_ground, vehicle_parking_pose,
        },
    },
};
use bevy::{
    math::{DQuat, DVec2, DVec3},
    prelude::*,
};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, SeqAccess, Visitor},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    marker::PhantomData,
};

pub const MAX_GROUP: usize = 16;
pub const MAX_FIELDS: usize = 24;
const MAX_JOBS: usize = 64;
const MAX_CANDIDATES: usize = 96;
const PREFLIGHT_STEPS: f64 = 192.; // work budget, no invented travel speed/range
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DispatchUnit {
    Robot(RobotId),
    Vehicle(VehicleId),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitGroup {
    All,
    Robots,
    Helpers,
}
impl UnitGroup {
    pub fn includes(self, u: DispatchUnit) -> bool {
        matches!(
            (self, u),
            (Self::All, _)
                | (Self::Robots, DispatchUnit::Robot(_))
                | (Self::Helpers, DispatchUnit::Vehicle(_))
        )
    }
}

/// The exact currently rendered E210 camera is a VIEW WITNESS, not a local
/// camera authority claim for the remote player. Actor/sequence and actual
/// ownership come exclusively from the existing accepted Action stream.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DispatchView {
    pub eye: DVec3,
    pub rotation: DQuat,
    pub fov: f64,
    pub aspect: f64,
    pub far_m: f64,
}
impl DispatchView {
    pub fn from_output(out: Output, view_size: Vec2, r: f64) -> Option<Self> {
        if out.stage != Stage::Orbit || !view_size.is_finite() || view_size.min_element() <= 0. {
            return None;
        }
        let v = Self {
            eye: out.pose.eye,
            rotation: out.pose.rotation,
            fov: out.pose.lens.fov_rad,
            aspect: view_size.x as f64 / view_size.y as f64,
            far_m: out.pose.lens.far_m,
        };
        v.valid(r).then_some(v)
    }
    pub fn valid(self, r: f64) -> bool {
        r.is_finite()
            && r > 0.
            && self.eye.is_finite()
            && self.eye.length() >= r * 1.001
            && self.eye.length() <= r * 4.65
            && self.rotation.is_finite()
            && (self.rotation.length_squared() - 1.).abs() < 1e-5
            && self.fov.is_finite()
            && (0.12..2.6).contains(&self.fov)
            && self.aspect.is_finite()
            && (0.25..5.).contains(&self.aspect)
            && self.far_m.is_finite()
            && self.far_m > 0.
            && self.far_m <= r * 30. + 3000.
            && (self.rotation * DVec3::NEG_Z).dot(-self.eye.normalize()) > 0.15
    }
    /// Real camera perspective, normalized logical viewport. No screen-space
    /// wrap and never a marker from the invisible antipodal hemisphere.
    pub fn project(self, p: DVec3) -> Option<DVec2> {
        if !p.is_finite() || p.try_normalize()?.dot(self.eye.try_normalize()?) <= 0. {
            return None;
        }
        let local = self.rotation.inverse() * (p - self.eye);
        let z = -local.z;
        let tangent = (self.fov * 0.5).tan();
        if z <= 0. || z > self.far_m || !tangent.is_finite() || tangent <= 0. {
            return None;
        }
        let xy = DVec2::new(
            0.5 + local.x / (2. * z * tangent * self.aspect),
            0.5 - local.y / (2. * z * tangent),
        );
        (xy.is_finite() && xy.cmpge(DVec2::ZERO).all() && xy.cmple(DVec2::ONE).all()).then_some(xy)
    }
    pub fn visible(self, surface: &DepthSurface, p: DVec3) -> bool {
        if self.project(p).is_none() {
            return false;
        }
        let d = p - self.eye;
        let distance = d.length();
        if !distance.is_finite() || distance <= 0. {
            return false;
        }
        // Actual E98 solid volume, not just projected point or unit sphere.
        // A hit on the unit's own ground anchor is fine; any foreground
        // terrain before it (including back side of curved near wall) isn't.
        match raycast(surface, self.eye, d, distance) {
            Ok(None) => true,
            Ok(Some(hit)) => hit.distance_m + 0.12 >= distance,
            Err(_) => false,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectedUnit {
    pub id: DispatchUnit,
    pub pos: DVec3,
    pub uv: DVec2,
}
fn unit_position(c: &Context, id: DispatchUnit) -> Option<DVec3> {
    match id {
        DispatchUnit::Robot(id) => c.robots.all.get(&id).map(|r| r.pos),
        DispatchUnit::Vehicle(id) => c
            .fleet
            .all
            .get(&id)
            .filter(|v| v.kind.is_worker() && !matches!(v.driver, Some(Driver::Player(_))))
            .map(|v| v.pos),
    }
}
/// Selection is evaluated only on a user gesture/group operation, not a
/// per-frame O(fleet * terrain raycast) loop. Coarse project/hemisphere first,
/// bounded nearest candidates then exact E98 occlusion; deterministic order.
pub fn select_visible(
    c: &Context,
    view: DispatchView,
    group: UnitGroup,
    min: DVec2,
    max: DVec2,
) -> Vec<ProjectedUnit> {
    if !view.valid(c.grid.radius()) || !min.is_finite() || !max.is_finite() {
        return Vec::new();
    }
    let (a, b) = (
        min.min(max).clamp(DVec2::ZERO, DVec2::ONE),
        min.max(max).clamp(DVec2::ZERO, DVec2::ONE),
    );
    let center = (a + b) * 0.5;
    let Some(vol) = c.ice.volume() else {
        return Vec::new();
    };
    let surface = DepthSurface::new(c.grid, vol);
    let mut candidates = Vec::new();
    for id in c
        .robots
        .all
        .keys()
        .map(|id| DispatchUnit::Robot(*id))
        .chain(c.fleet.all.keys().map(|id| DispatchUnit::Vehicle(*id)))
    {
        if !group.includes(id) {
            continue;
        }
        let Some(pos) = unit_position(c, id) else {
            continue;
        };
        let Some(uv) = view.project(pos) else {
            continue;
        };
        if uv.cmpge(a).all() && uv.cmple(b).all() {
            candidates.push(ProjectedUnit { id, pos, uv });
        }
    }
    candidates.sort_by(|x, y| {
        x.uv.distance_squared(center)
            .total_cmp(&y.uv.distance_squared(center))
            .then(x.id.cmp(&y.id))
    });
    candidates
        .into_iter()
        .take(MAX_CANDIDATES)
        .filter(|p| view.visible(&surface, p.pos))
        .take(MAX_GROUP)
        .collect()
}
pub fn field_visible(c: &Context, view: DispatchView, hex: HexId) -> bool {
    if hex.0 as usize >= c.grid.len() || !view.valid(c.grid.radius()) {
        return false;
    }
    let Some(vol) = c.ice.volume() else {
        return false;
    };
    let surface = DepthSurface::new(c.grid, vol);
    let dir = c.grid.center(hex);
    surface
        .outer_radius_m(dir)
        .is_some_and(|r| view.visible(&surface, dir * r))
}
fn bounded<'de, D: Deserializer<'de>, T: Deserialize<'de>, const N: usize>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    struct V<T, const N: usize>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const N: usize> Visitor<'de> for V<T, N> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(f, "at most {N} values")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            if seq.size_hint().unwrap_or(0) > N {
                return Err(de::Error::custom("E211 selection exceeds bound"));
            }
            let mut out = Vec::new();
            while let Some(v) = seq.next_element()? {
                if out.len() == N {
                    return Err(de::Error::custom("E211 selection exceeds bound"));
                }
                out.push(v);
            }
            Ok(out)
        }
    }
    d.deserialize_seq(V::<T, N>(PhantomData))
}
fn bounded_units<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<DispatchUnit>, D::Error> {
    bounded::<_, _, MAX_GROUP>(d)
}
fn bounded_fields<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<HexId>, D::Error> {
    bounded::<_, _, MAX_FIELDS>(d)
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DispatchCommand {
    /// Ordered highest priority first, distribute distinct actual fields to
    /// existing units; no duplicate target stack or second path planner.
    Assign {
        #[serde(deserialize_with = "bounded_fields")]
        fields: Vec<HexId>,
    },
    Pause,
    Resume,
    Recall,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DispatchRequest {
    pub view: DispatchView,
    #[serde(deserialize_with = "bounded_units")]
    pub units: Vec<DispatchUnit>,
    pub command: DispatchCommand,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DispatchResult {
    Accepted,
    Paused,
    Recalled,
    Queued,
    Finished,
    Stalled,
    Unauthorized,
    Stale,
    Invisible,
    InvalidTarget,
    AlreadyCleared,
    UnknownUnit,
    HumanDriver,
    NoHelper,
    NoEnergy,
    UnsafeTerrain,
    NoDistinctField,
    Conflict,
    NoJob,
    Capacity,
    RejectedByOwner,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobPhase {
    Active,
    Paused,
    Waiting,
    Stalled,
    Finished,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JobView {
    pub owner: OrderId,
    pub current: Option<HexId>,
    #[serde(deserialize_with = "bounded_fields")]
    pub queue: Vec<HexId>,
    pub phase: JobPhase,
    pub status: DispatchResult,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitReceipt {
    pub unit: DispatchUnit,
    pub result: DispatchResult,
    pub target: Option<HexId>,
}
fn bounded_receipts<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<UnitReceipt>, D::Error> {
    bounded::<_, _, MAX_GROUP>(d)
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DispatchReceipt {
    pub order: OrderId,
    #[serde(deserialize_with = "bounded_receipts")]
    pub results: Vec<UnitReceipt>,
}
#[derive(Resource, Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "DispatchSnapshotWire")]
pub struct DispatchSnapshot {
    pub jobs: BTreeMap<DispatchUnit, JobView>,
    pub receipts: BTreeMap<PlayerId, DispatchReceipt>,
}
#[derive(Deserialize)]
struct DispatchSnapshotWire {
    jobs: BTreeMap<DispatchUnit, JobView>,
    receipts: BTreeMap<PlayerId, DispatchReceipt>,
}
impl TryFrom<DispatchSnapshotWire> for DispatchSnapshot {
    type Error = String;
    fn try_from(w: DispatchSnapshotWire) -> Result<Self, String> {
        let actor = |id| matches!(id, PlayerId::HOST | PlayerId::GUEST);
        if w.jobs.len() > MAX_JOBS || w.receipts.len() > 2 {
            return Err("E211 invalid transient size".into());
        }
        for j in w.jobs.values() {
            let mut distinct = BTreeSet::new();
            if !actor(j.owner.player)
                || j.owner.seq == 0
                || j.queue
                    .iter()
                    .any(|h| Some(*h) == j.current || !distinct.insert(*h))
            {
                return Err("E211 invalid job".into());
            }
        }
        for (p, r) in &w.receipts {
            if !actor(*p) || r.order.player != *p || r.order.seq == 0 {
                return Err("E211 invalid receipt actor".into());
            }
        }
        Ok(Self {
            jobs: w.jobs,
            receipts: w.receipts,
        })
    }
}

/// Authority-only exact provenance for generated ordinary assignment actions.
/// No UI/send resource, no wire encoding, one tick, exact both actor/seq and
/// machine/target. The two existing assignment owners check this in addition
/// to their unchanged player-on-field predicate. Manual actions cannot mint.
#[derive(Resource, Default)]
pub struct DispatchAuthorization {
    exact: Vec<(OrderId, DispatchUnit, Option<HexId>)>,
}
impl DispatchAuthorization {
    pub fn permits(&self, order: OrderId, unit: DispatchUnit, target: Option<HexId>) -> bool {
        self.exact.contains(&(order, unit, target))
    }
}

pub struct Context<'a> {
    pub grid: &'a PlanetGrid,
    pub ice: &'a IceWorld,
    pub values: &'a Balancing,
    pub players: &'a Players,
    pub robots: &'a Robots,
    pub fleet: &'a Fleet,
    pub helpers: &'a Helpers,
    pub tick: u64,
}
fn owner_role(c: &Context, role: Role, id: PlayerId) -> bool {
    role != Role::Guest
        && matches!(id, PlayerId::HOST | PlayerId::GUEST)
        && (role != Role::Solo || id == PlayerId::HOST)
        && c.players.get(id).is_some_and(|p| p.connected)
}
fn assignment(c: &Context, u: DispatchUnit) -> Option<HexId> {
    match u {
        DispatchUnit::Robot(id) => c.robots.all.get(&id).and_then(|r| r.hex),
        DispatchUnit::Vehicle(id) => c
            .fleet
            .all
            .get(&id)
            .filter(|v| v.driver == Some(Driver::Helper))
            .and_then(|_| c.helpers.assigned.get(&id).copied()),
    }
}
fn human(c: &Context, u: DispatchUnit) -> bool {
    match u {
        DispatchUnit::Vehicle(id) => {
            c.fleet
                .all
                .get(&id)
                .is_some_and(|v| matches!(v.driver, Some(Driver::Player(_))))
                || c.players
                    .0
                    .iter()
                    .any(|p| p.connected && p.vehicle == Some(id))
        }
        _ => false,
    }
}
fn eligible(
    c: &Context,
    u: DispatchUnit,
    free: &mut usize,
    assigning: bool,
) -> Result<(), DispatchResult> {
    match u {
        DispatchUnit::Robot(id) => {
            let r = c.robots.all.get(&id).ok_or(DispatchResult::UnknownUnit)?;
            if !matches!(r.key.as_str(), "kleiner_roboter" | "grosser_roboter") {
                return Err(DispatchResult::UnknownUnit);
            }
        }
        DispatchUnit::Vehicle(id) => {
            let v = c
                .fleet
                .all
                .get(&id)
                .filter(|v| v.kind.is_worker())
                .ok_or(DispatchResult::UnknownUnit)?;
            if human(c, u) {
                return Err(DispatchResult::HumanDriver);
            }
            if assigning {
                if v.capacity(c.values) > 0. && (!v.energy.is_finite() || v.energy <= 0.) {
                    return Err(DispatchResult::NoEnergy);
                }
                match v.driver {
                    Some(Driver::Helper) if c.helpers.assigned.contains_key(&id) => (),
                    None if *free > 0 => *free -= 1,
                    _ => return Err(DispatchResult::NoHelper),
                }
            }
        }
    }
    Ok(())
}
fn geometry(
    c: &Context,
    u: DispatchUnit,
) -> Option<(DVec3, DVec3, ContactSpec, Option<VehicleKind>, f64, bool)> {
    let profile = &c.ice.volume()?.profile;
    match u {
        DispatchUnit::Robot(id) => {
            let b = c.robots.all.get(&id)?;
            let s = match b.key.as_str() {
                "kleiner_roboter" => &c.values.automatisierung.kleiner_roboter,
                "grosser_roboter" => &c.values.automatisierung.grosser_roboter,
                _ => return None,
            };
            Some((
                b.pos,
                b.forward,
                profile.strata.fahrwerk.robot(&b.key, s.breite_m)?,
                None,
                s.tempo_m_pro_s,
                false,
            ))
        }
        DispatchUnit::Vehicle(id) => {
            let v = c.fleet.all.get(&id)?;
            Some((
                v.pos,
                v.forward,
                profile.strata.fahrwerk.vehicle(v.kind).clone(),
                Some(v.kind),
                v.max_speed(c.values),
                v.flying,
            ))
        }
    }
}
fn distance(a: DVec3, b: DVec3, r: f64) -> f64 {
    a.normalize_or_zero().angle_between(b.normalize_or_zero()) * r
}
/// Actual E109 support, same ContactSpec and bounded initial swept path;
/// for distant work the existing real path planner owns navigation. No
/// endpoint-only guarantee: stalled jobs are cancelled by progress monitor.
fn reachable(c: &Context, u: DispatchUnit, hex: HexId) -> Result<(), DispatchResult> {
    if hex.0 as usize >= c.grid.len() {
        return Err(DispatchResult::InvalidTarget);
    }
    if c.ice.is_complete(hex) {
        return Err(DispatchResult::AlreadyCleared);
    }
    let contact = VolumeContact::new(c.grid, Some(c.ice)).ok_or(DispatchResult::UnsafeTerrain)?;
    let (pos, fwd, spec, kind, speed, flying) =
        geometry(c, u).ok_or(DispatchResult::UnknownUnit)?;
    if !pos.is_finite() || !fwd.is_finite() || !speed.is_finite() || speed <= 0. {
        return Err(DispatchResult::UnsafeTerrain);
    }
    let center = c.grid.center(hex);
    let candidate = std::iter::once(center)
        .chain(
            c.grid
                .corners(hex)
                .iter()
                .map(|&p| (center * 0.35 + p * 0.65).normalize()),
        )
        .find(|&dir| {
            let forward = (dir - pos.normalize())
                .reject_from_normalized(dir)
                .normalize_or(dir.any_orthonormal_vector());
            if let Some(kind) = kind {
                vehicle_parking_pose(&contact, kind, dir, forward).is_some()
            } else {
                parking_pose(&contact, &spec, dir, forward).is_some()
            }
        })
        .ok_or(DispatchResult::UnsafeTerrain)?;
    if flying || kind == Some(VehicleKind::Raumschiff) {
        return Ok(());
    } // existing real flight/landing owner
    let r = c.grid.radius();
    let start = pos.normalize();
    let dist = distance(start, candidate, r);
    if dist < 0.1 {
        return Ok(());
    }
    let step = (contact.sample_step_m() * PREFLIGHT_STEPS)
        .max(0.1)
        .min(dist);
    let a = step / r;
    let heading = candidate
        .reject_from_normalized(start)
        .try_normalize()
        .ok_or(DispatchResult::UnsafeTerrain)?;
    let wanted = (start * a.cos() + heading * a.sin()).normalize() * pos.length();
    let settle = contact.profile().strata.fahrwerk.absinken_m_pro_s;
    let result = if let Some(kind) = kind {
        traverse_vehicle_ground(
            &contact, &spec, kind, 0., pos, fwd, wanted, heading, 1., settle,
        )
    } else {
        traverse_ground(&contact, &spec, pos, fwd, wanted, heading, 1., settle)
    };
    if result.supported
        && (result.blocked.is_none() || result.blocked == Some(BlockReason::Settling))
        && (result.fraction >= 0.99 || result.blocked == Some(BlockReason::Settling))
    {
        return Ok(());
    }
    // Reuse the game's genuine existing bypass proof, not a synthetic path.
    if detour(&contact, &spec, result.pos, result.forward, candidate).is_some() {
        Ok(())
    } else {
        Err(DispatchResult::UnsafeTerrain)
    }
}
#[derive(Clone)]
struct Job {
    view: JobView,
    best_distance: f64,
    last_progress: u64,
    work: f64,
}
impl Job {
    fn new(owner: OrderId, current: HexId, queue: Vec<HexId>, tick: u64) -> Self {
        Self {
            view: JobView {
                owner,
                current: Some(current),
                queue,
                phase: JobPhase::Active,
                status: DispatchResult::Accepted,
            },
            best_distance: f64::INFINITY,
            last_progress: tick,
            work: -1.,
        }
    }
}
#[derive(Clone)]
struct Pending {
    order: OrderId,
    unit: DispatchUnit,
    target: Option<HexId>,
    job: Option<Job>,
    success: DispatchResult,
    report: bool,
}
#[derive(Resource, Default)]
struct DispatchAuthority {
    epoch: Option<u64>,
    jobs: BTreeMap<DispatchUnit, Job>,
    pending: Vec<Pending>,
    last: BTreeMap<PlayerId, u32>,
    receipts: BTreeMap<PlayerId, DispatchReceipt>,
}
impl DispatchAuthority {
    fn reply(
        &mut self,
        order: OrderId,
        u: DispatchUnit,
        result: DispatchResult,
        target: Option<HexId>,
    ) {
        let r = self
            .receipts
            .entry(order.player)
            .or_insert_with(|| DispatchReceipt {
                order,
                results: Vec::new(),
            });
        if r.order.player == order.player && r.order.seq > order.seq {
            return;
        }
        if r.order != order {
            *r = DispatchReceipt {
                order,
                results: Vec::new(),
            };
        }
        if let Some(row) = r.results.iter_mut().find(|r| r.unit == u) {
            *row = UnitReceipt {
                unit: u,
                result,
                target,
            };
        } else if r.results.len() < MAX_GROUP {
            r.results.push(UnitReceipt {
                unit: u,
                result,
                target,
            });
        }
    }
    fn emit(&mut self, auth: &mut DispatchAuthorization, generated: &mut Vec<Action>, p: Pending) {
        let kind = match p.unit {
            DispatchUnit::Robot(robot) => ActionKind::AssignRobot {
                robot,
                hex: p.target,
            },
            DispatchUnit::Vehicle(vehicle) => ActionKind::AssignDriver {
                vehicle,
                hex: p.target,
            },
        };
        auth.exact.push((p.order, p.unit, p.target));
        generated.push(Action {
            player: p.order.player,
            seq: p.order.seq,
            kind,
        });
        self.pending.push(p);
    }
}
fn manual_claims(actions: &[Action]) -> BTreeSet<DispatchUnit> {
    actions
        .iter()
        .filter_map(|a| match a.kind {
            ActionKind::AssignRobot { robot, .. } => Some(DispatchUnit::Robot(robot)),
            ActionKind::AssignDriver { vehicle, .. } | ActionKind::EnterVehicle(vehicle) => {
                Some(DispatchUnit::Vehicle(vehicle))
            }
            _ => None,
        })
        .collect()
}
fn request(
    c: &Context,
    role: Role,
    authority: &mut DispatchAuthority,
    auth: &mut DispatchAuthorization,
    generated: &mut Vec<Action>,
    claimed: &mut BTreeSet<DispatchUnit>,
    free: &mut usize,
    order: OrderId,
    q: &DispatchRequest,
) {
    if q.units.len() > MAX_GROUP || q.units.is_empty() {
        return;
    }
    let deny = if !owner_role(c, role, order.player) {
        Some(DispatchResult::Unauthorized)
    } else if order.seq == 0
        || authority
            .last
            .get(&order.player)
            .is_some_and(|s| order.seq <= *s)
    {
        Some(DispatchResult::Stale)
    } else if !q.view.valid(c.grid.radius())
        || q.units.iter().copied().collect::<BTreeSet<_>>().len() != q.units.len()
    {
        Some(DispatchResult::Invisible)
    } else {
        None
    };
    if let Some(result) = deny {
        if result == DispatchResult::Stale {
            return;
        }
        if owner_role(c, role, order.player) && order.seq > 0 {
            for &u in &q.units {
                authority.reply(order, u, result, None);
            }
        }
        return;
    }
    authority.last.insert(order.player, order.seq);
    let section = if let DispatchCommand::Assign { fields } = &q.command {
        if fields.is_empty()
            || fields.len() > MAX_FIELDS
            || fields.iter().copied().collect::<BTreeSet<_>>().len() != fields.len()
            || fields.iter().any(|h| !field_visible(c, q.view, *h))
        {
            for &u in &q.units {
                authority.reply(order, u, DispatchResult::InvalidTarget, None);
            }
            return;
        }
        fields.clone()
    } else {
        Vec::new()
    };
    let Some(vol) = c.ice.volume() else {
        return;
    };
    let surface = DepthSurface::new(c.grid, vol);
    let mut eligible_units = Vec::new();
    for &u in &q.units {
        if claimed.contains(&u) {
            authority.reply(order, u, DispatchResult::Conflict, None);
            continue;
        }
        if human(c, u) {
            authority.reply(order, u, DispatchResult::HumanDriver, None);
            continue;
        }
        let Some(pos) = unit_position(c, u) else {
            authority.reply(order, u, DispatchResult::UnknownUnit, None);
            continue;
        };
        if !q.view.visible(&surface, pos) {
            authority.reply(order, u, DispatchResult::Invisible, None);
            continue;
        }
        eligible_units.push(u);
    }
    // Priority is explicit field order; distribute distinct fields without
    // suddenly stacking the same work lane on every selected worker.
    let mut staged = Vec::<(DispatchUnit, Vec<HexId>)>::new();
    if matches!(q.command, DispatchCommand::Assign { .. }) {
        let mut reserved: BTreeSet<_> = authority
            .jobs
            .iter()
            .filter(|(u, _)| !eligible_units.contains(u))
            .flat_map(|(_, j)| {
                j.view
                    .current
                    .into_iter()
                    .chain(j.view.queue.iter().copied())
            })
            .collect();
        // A prior accepted request in this SAME tick has not yet reached the
        // actual machine owner. Reserve its pending current/ordered fields
        // too; disjoint unit requests cannot create a duplicate target stack.
        reserved.extend(
            authority
                .pending
                .iter()
                .filter_map(|p| p.job.as_ref())
                .flat_map(|j| {
                    j.view
                        .current
                        .into_iter()
                        .chain(j.view.queue.iter().copied())
                }),
        );
        reserved.extend(
            c.robots
                .all
                .iter()
                .filter(|(id, _)| !eligible_units.contains(&DispatchUnit::Robot(**id)))
                .filter_map(|(_, r)| r.hex),
        );
        reserved.extend(
            c.helpers
                .assigned
                .iter()
                .filter(|(id, _)| !eligible_units.contains(&DispatchUnit::Vehicle(**id)))
                .map(|(_, h)| *h),
        );
        let mut fields: Vec<_> = section
            .iter()
            .copied()
            .filter(|h| !c.ice.is_complete(*h) && !reserved.contains(h))
            .collect();
        for &u in &eligible_units {
            let mut capacity = *free;
            if let Err(e) = eligible(c, u, &mut capacity, true) {
                authority.reply(order, u, e, None);
                continue;
            }
            let pending_new = authority
                .pending
                .iter()
                .filter(|p| p.job.is_some() && !authority.jobs.contains_key(&p.unit))
                .count();
            if authority.jobs.len() + pending_new + staged.len() >= MAX_JOBS
                && !authority.jobs.contains_key(&u)
            {
                authority.reply(order, u, DispatchResult::Capacity, None);
                continue;
            }
            if fields.is_empty() {
                authority.reply(order, u, DispatchResult::NoDistinctField, None);
                continue;
            }
            // A heavy worker may not reach a field a light robot can reach.
            // Do not discard failed candidates from the other actual workers.
            let initial = fields.iter().position(|&h| reachable(c, u, h).is_ok());
            let Some(i) = initial else {
                authority.reply(order, u, DispatchResult::UnsafeTerrain, None);
                continue;
            };
            let h = fields.remove(i);
            *free = capacity;
            staged.push((u, vec![h]));
        }
        if !staged.is_empty() {
            for (i, h) in fields.into_iter().enumerate() {
                let n = i % staged.len();
                staged[n].1.push(h);
            }
        }
        for (u, mut fields) in staged {
            let first = fields.remove(0);
            claimed.insert(u);
            authority.emit(
                auth,
                generated,
                Pending {
                    order,
                    unit: u,
                    target: Some(first),
                    job: Some(Job::new(order, first, fields, c.tick)),
                    success: DispatchResult::Accepted,
                    report: true,
                },
            );
        }
        return;
    }
    for u in eligible_units {
        let existing = authority.jobs.get(&u).cloned();
        let (target, job, success) = match q.command {
            DispatchCommand::Pause => {
                if existing.is_none() && authority.jobs.len() + authority.pending.len() >= MAX_JOBS
                {
                    authority.reply(order, u, DispatchResult::Capacity, None);
                    continue;
                }
                let Some(mut j) = existing
                    .or_else(|| assignment(c, u).map(|h| Job::new(order, h, Vec::new(), c.tick)))
                else {
                    authority.reply(order, u, DispatchResult::NoJob, None);
                    continue;
                };
                j.view.owner = order;
                j.view.phase = JobPhase::Paused;
                j.view.status = DispatchResult::Paused;
                (None, Some(j), DispatchResult::Paused)
            }
            DispatchCommand::Recall => {
                if existing.is_none() && assignment(c, u).is_none() {
                    authority.reply(order, u, DispatchResult::NoJob, None);
                    continue;
                }
                (None, None, DispatchResult::Recalled)
            }
            DispatchCommand::Resume => {
                let Some(mut j) = existing else {
                    authority.reply(order, u, DispatchResult::NoJob, None);
                    continue;
                };
                if !matches!(
                    j.view.phase,
                    JobPhase::Paused | JobPhase::Waiting | JobPhase::Stalled
                ) {
                    authority.reply(order, u, DispatchResult::Conflict, j.view.current);
                    continue;
                }
                let mut fields = j
                    .view
                    .current
                    .into_iter()
                    .chain(j.view.queue.iter().copied())
                    .filter(|h| !c.ice.is_complete(*h));
                let Some(h) = fields.next() else {
                    authority.reply(order, u, DispatchResult::Finished, None);
                    continue;
                };
                let mut capacity = *free;
                if let Err(e) = eligible(c, u, &mut capacity, true).and_then(|_| reachable(c, u, h))
                {
                    authority.reply(order, u, e, Some(h));
                    continue;
                }
                *free = capacity;
                j = Job::new(order, h, fields.collect(), c.tick);
                (Some(h), Some(j), DispatchResult::Accepted)
            }
            DispatchCommand::Assign { .. } => unreachable!(),
        };
        claimed.insert(u);
        authority.emit(
            auth,
            generated,
            Pending {
                order,
                unit: u,
                target,
                job,
                success,
                report: true,
            },
        );
    }
}
fn monitor(
    c: &Context,
    role: Role,
    authority: &mut DispatchAuthority,
    auth: &mut DispatchAuthorization,
    generated: &mut Vec<Action>,
    claimed: &mut BTreeSet<DispatchUnit>,
    free: &mut usize,
) {
    let ids: Vec<_> = authority.jobs.keys().copied().collect();
    for u in ids {
        if claimed.contains(&u) {
            continue;
        }
        let Some(mut j) = authority.jobs.get(&u).cloned() else {
            continue;
        };
        if unit_position(c, u).is_none() || human(c, u) {
            authority.jobs.remove(&u);
            continue;
        }
        if j.view.phase == JobPhase::Finished
            && c.tick.saturating_sub(j.last_progress) > 10 * TICK_HZ as u64
        {
            authority.jobs.remove(&u);
            continue;
        }
        if j.view.phase != JobPhase::Active {
            continue;
        }
        let Some(h) = j.view.current else {
            continue;
        };
        if c.ice.is_complete(h) {
            // Actual completed volume: next explicit priority field only.
            let fields: Vec<_> = j
                .view
                .queue
                .iter()
                .copied()
                .filter(|f| !c.ice.is_complete(*f))
                .collect();
            let Some((&next, rest)) = fields.split_first() else {
                j.view.phase = JobPhase::Finished;
                j.last_progress = c.tick;
                j.view.status = DispatchResult::Finished;
                j.view.current = None;
                j.view.queue.clear();
                authority.jobs.insert(u, j);
                continue;
            };
            if !owner_role(c, role, j.view.owner.player) {
                j.view.phase = JobPhase::Waiting;
                j.view.status = DispatchResult::Unauthorized;
                j.view.current = Some(next);
                j.view.queue = rest.to_vec();
                authority.jobs.insert(u, j);
                continue;
            }
            let mut available = *free;
            match eligible(c, u, &mut available, true).and_then(|_| reachable(c, u, next)) {
                Ok(()) => {
                    *free = available;
                    let order = j.view.owner;
                    claimed.insert(u);
                    authority.emit(
                        auth,
                        generated,
                        Pending {
                            order,
                            unit: u,
                            target: Some(next),
                            job: Some(Job::new(order, next, rest.to_vec(), c.tick)),
                            success: DispatchResult::Accepted,
                            report: false,
                        },
                    );
                }
                Err(e) => {
                    j.view.phase = JobPhase::Waiting;
                    j.view.status = e;
                    j.view.current = Some(next);
                    j.view.queue = rest.to_vec();
                    authority.jobs.insert(u, j);
                }
            }
            continue;
        }
        if assignment(c, u) != Some(h) {
            authority.jobs.remove(&u);
            continue;
        }
        let Some((pos, _, _, _, speed, _)) = geometry(c, u) else {
            continue;
        };
        let d = distance(pos, c.grid.center(h), c.grid.radius());
        let progress = c.ice.progress(h);
        // Track the best actual approach and real field melt, not input or
        // wheel spin. Repeated oscillation never resets the best-distance bar.
        let working = match u {
            DispatchUnit::Robot(id) => c.robots.all.get(&id).is_some_and(|r| r.working),
            DispatchUnit::Vehicle(id) => c.fleet.all.get(&id).is_some_and(|v| v.working),
        };
        let real_work = working && c.grid.hex_at(pos.normalize()) == h && progress > j.work + 1e-7;
        if d + 0.35 < j.best_distance || real_work {
            j.best_distance = j.best_distance.min(d);
            j.work = progress;
            j.last_progress = c.tick;
            authority.jobs.insert(u, j);
            continue;
        }
        // Same underlying vehicle solver's meaningful detour distance/speed
        // sets a generous bounded grace, never an endless retry/circle.
        let grace_s = (20.
            + 4. * c.ice.volume().unwrap().profile.strata.fahrwerk.umweg_m / speed.max(0.01))
        .clamp(20., 120.);
        if c.tick.saturating_sub(j.last_progress) > (grace_s * TICK_HZ) as u64 {
            j.view.phase = JobPhase::Stalled;
            j.view.status = DispatchResult::Stalled;
            claimed.insert(u);
            authority.emit(
                auth,
                generated,
                Pending {
                    order: j.view.owner,
                    unit: u,
                    target: None,
                    job: Some(j),
                    success: DispatchResult::Stalled,
                    report: false,
                },
            );
        }
    }
}
fn context<'a>(world: &'a World) -> Option<Context<'a>> {
    let ice = world.get_resource::<IceWorld>()?;
    Some(Context {
        grid: world.get_resource::<PlanetGrid>()?,
        ice,
        values: world.get_resource::<Balancing>()?,
        players: world.get_resource::<Players>()?,
        robots: world.get_resource::<Robots>()?,
        fleet: world.get_resource::<Fleet>()?,
        helpers: world.get_resource::<Helpers>()?,
        tick: ice.volume()?.simulation_tick,
    })
}
pub fn read_context(world: &World) -> Option<Context<'_>> {
    context(world)
}
fn reset(world: &mut World) {
    world.insert_resource(DispatchAuthority::default());
    world.insert_resource(DispatchAuthorization::default());
    world.insert_resource(DispatchSnapshot::default());
}
fn prepare(world: &mut World) {
    let role = world.get_resource::<Role>().copied().unwrap_or_default();
    if role == Role::Guest {
        return;
    }
    let epoch = world.get_resource::<SnapshotEpoch>().map_or(0, |e| e.0);
    let actions = world.resource::<TickActions>().0.clone();
    let mut generated = Vec::new();
    world.resource_scope(|world, mut a: Mut<DispatchAuthority>| {
        world.resource_scope(|world, mut auth: Mut<DispatchAuthorization>| {
            auth.exact.clear();
            a.pending.clear();
            if a.epoch != Some(epoch) {
                *a = DispatchAuthority {
                    epoch: Some(epoch),
                    ..default()
                };
            }
            let Some(c) = context(world) else {
                return;
            };
            a.last
                .retain(|p, _| c.players.get(*p).is_some_and(|p| p.connected));
            a.receipts
                .retain(|p, _| c.players.get(*p).is_some_and(|p| p.connected));
            let mut claimed = manual_claims(&actions);
            let mut free = (c.helpers.owned as usize).saturating_sub(c.helpers.assigned.len());
            // Preserve the established authenticated batch order; manual existing
            // direct controls always win, then first accepted remote request.
            for action in &actions {
                if let ActionKind::Dispatch { request: q } = &action.kind {
                    request(
                        &c,
                        role,
                        &mut a,
                        &mut auth,
                        &mut generated,
                        &mut claimed,
                        &mut free,
                        action.order(),
                        q,
                    );
                }
            }
            if c.tick % (TICK_HZ as u64) == 0 {
                monitor(
                    &c,
                    role,
                    &mut a,
                    &mut auth,
                    &mut generated,
                    &mut claimed,
                    &mut free,
                );
            }
        })
    });
    world.resource_mut::<TickActions>().0.extend(generated);
}
fn confirm(world: &mut World) {
    if world.get_resource::<Role>() == Some(&Role::Guest) {
        return;
    }
    world.resource_scope(|world, mut a: Mut<DispatchAuthority>| {
        let Some(c) = context(world) else {
            return;
        };
        for p in std::mem::take(&mut a.pending) {
            let actual = assignment(&c, p.unit);
            let complete = p.target.is_some_and(|h| c.ice.is_complete(h));
            let good = !human(&c, p.unit) && (actual == p.target || (complete && actual.is_none()));
            if good {
                if let Some(j) = p.job {
                    a.jobs.insert(p.unit, j);
                } else {
                    a.jobs.remove(&p.unit);
                }
                if p.report {
                    a.reply(p.order, p.unit, p.success, p.target);
                }
            } else if p.report {
                a.reply(p.order, p.unit, DispatchResult::RejectedByOwner, p.target);
            }
        }
        a.jobs.retain(|u, j| {
            unit_position(&c, *u).is_some()
                && !human(&c, *u)
                && (j.view.phase != JobPhase::Active
                    || j.view
                        .current
                        .is_some_and(|h| c.ice.is_complete(h) || assignment(&c, *u) == Some(h)))
        });
        let next = DispatchSnapshot {
            jobs: a.jobs.iter().map(|(u, j)| (*u, j.view.clone())).collect(),
            receipts: a.receipts.clone(),
        };
        world.resource_mut::<DispatchSnapshot>().set_if_neq(next);
    });
    world.resource_mut::<DispatchAuthorization>().exact.clear();
}
/// Central confirmed disconnect before same-tick guest sequence reset. Keep
/// accepted team jobs, but discard transient request high-water/receipt.
pub fn forget_player(world: &mut World, id: PlayerId) {
    if let Some(mut a) = world.get_resource_mut::<DispatchAuthority>() {
        a.last.remove(&id);
        a.receipts.remove(&id);
    }
    if let Some(mut view) = world.get_resource_mut::<DispatchSnapshot>() {
        if view.receipts.contains_key(&id) {
            view.receipts.remove(&id);
        }
    }
}
fn simulation_owner(role: Res<Role>, mode: Option<Res<crate::input::InputMode>>) -> bool {
    *role != Role::Guest
        && !(*role == Role::Solo && mode.as_deref() == Some(&crate::input::InputMode::Menu))
}
pub struct DispatchPlugin;
impl Plugin for DispatchPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DispatchAuthority>()
            .init_resource::<DispatchAuthorization>()
            .replicate_transient::<DispatchSnapshot>("dispatch")
            .add_systems(RoundSetup, reset)
            .add_systems(OnExit(GameState::Playing), reset)
            .add_systems(
                FixedUpdate,
                prepare
                    .after(SimSet::Movement)
                    .before(SimSet::Systems)
                    .run_if(in_state(GameState::Playing))
                    .run_if(simulation_owner),
            )
            .add_systems(
                FixedUpdate,
                confirm
                    .after(SimSet::AfterThaw)
                    .before(SimSet::Output)
                    .run_if(in_state(GameState::Playing))
                    .run_if(simulation_owner),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        automation::robots::Robot,
        balancing::strata::WorldSeed,
        game::home_base::HomeBase,
        input::{CameraMode, InputMode},
        planet::{
            strategy_camera::{
                Binding, BodyPose, Intent, Lens, OwnerFrame, OwnerIdentity, Step, StrategyCamera,
            },
            volume_round::VolumeRound,
        },
    };
    fn actual() -> (World, DispatchView, HexId) {
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut ice = IceWorld::new(&grid, profile.abschluss_prozent);
        ice.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
        let surface = DepthSurface::new(&grid, ice.volume().unwrap());
        let dir = home.anchor;
        let front = dir * surface.outer_radius_m(dir).unwrap();
        let back = -dir * surface.outer_radius_m(-dir).unwrap();
        let mut players = Players::default();
        for (id, pos) in [(PlayerId::HOST, front), (PlayerId::GUEST, back)] {
            players.join(
                id,
                PlayerPose {
                    pos,
                    look: pos.normalize().any_orthonormal_vector(),
                },
            );
        }
        let mut w = World::new();
        let camera = w.spawn_empty().id();
        let heading = dir.any_orthonormal_vector();
        let view = crate::player::controller::View::new(dir, heading, heading);
        let rotation = view.rotation();
        let rotation = DQuat::from_xyzw(
            rotation.x as f64,
            rotation.y as f64,
            rotation.z as f64,
            rotation.w as f64,
        )
        .normalize();
        let pose = BodyPose {
            eye: front + dir * 1.8,
            rotation,
            lens: Lens {
                fov_rad: 70_f64.to_radians(),
                near_m: 0.03,
                far_m: 8000.,
            },
        };
        let mut owner = OwnerFrame {
            binding: Binding {
                player: PlayerId::HOST,
                epoch: 7,
                camera,
            },
            frame: 0,
            identity: OwnerIdentity {
                mode: CameraMode::Walk,
                seat: None,
                cockpit: false,
            },
            pose,
        };
        let target = grid.hex_at(dir);
        let mut rig = StrategyCamera::default();
        let truth = players.0.clone();
        let mut out = rig
            .begin(
                GameState::Playing,
                InputMode::Play,
                true,
                true,
                owner,
                &players,
                &grid,
                &surface,
                Some(target),
                None,
            )
            .unwrap();
        for _ in 0..120 {
            if out.stage == Stage::Orbit {
                break;
            }
            owner.frame += 1;
            out = match rig
                .step(
                    owner,
                    &players,
                    &grid,
                    &surface,
                    GameState::Playing,
                    true,
                    true,
                    0.05,
                    Intent::default(),
                )
                .unwrap()
            {
                Step::Running(v) | Step::Handoff(v) => v,
                x => panic!("actual E210 orbit: {x:?}"),
            };
        }
        assert_eq!(out.stage, Stage::Orbit);
        assert_eq!(players.0, truth);
        let camera =
            DispatchView::from_output(out, Vec2::new(1920., 1080.), grid.radius()).unwrap();
        let contact = VolumeContact::new(&grid, Some(&ice)).unwrap();
        let spec = contact
            .profile()
            .strata
            .fahrwerk
            .robot(
                "kleiner_roboter",
                values.automatisierung.kleiner_roboter.breite_m,
            )
            .unwrap();
        let center = grid.center(target);
        let robot_front = std::iter::once(center)
            .chain(
                grid.corners(target)
                    .iter()
                    .map(|&p| (center * 0.35 + p * 0.65).normalize()),
            )
            .find_map(|d| parking_pose(&contact, &spec, d, d.any_orthonormal_vector()))
            .or_else(|| parking_pose(&contact, &spec, dir, heading))
            .expect("actual Seed42 supported robot footprint");
        let mut robots = Robots::default();
        for (id, p) in [(RobotId(0), robot_front), (RobotId(1), back)] {
            robots.all.insert(
                id,
                Robot {
                    id,
                    key: "kleiner_roboter".into(),
                    pos: p,
                    forward: p.normalize().any_orthonormal_vector(),
                    hex: None,
                    working: false,
                },
            );
        }
        robots.next = 2;
        w.insert_resource(grid);
        w.insert_resource(ice);
        w.insert_resource(values);
        w.insert_resource(players);
        w.insert_resource(robots);
        w.insert_resource(Fleet::default());
        w.insert_resource(Helpers::default());
        w.insert_resource(Role::Host);
        w.insert_resource(SnapshotEpoch(7));
        w.insert_resource(TickActions::default());
        w.insert_resource(DispatchAuthority::default());
        w.insert_resource(DispatchAuthorization::default());
        w.insert_resource(DispatchSnapshot::default());
        let c = context(&w).unwrap();
        let h = std::iter::once(target)
            .chain(c.grid.neighbors(target).iter().copied())
            .find(|h| {
                field_visible(&c, camera, *h)
                    && reachable(&c, DispatchUnit::Robot(RobotId(0)), *h).is_ok()
            })
            .expect("actual reachable Seed42 field adjacent to starter");
        (w, camera, h)
    }
    fn action(
        player: PlayerId,
        seq: u32,
        view: DispatchView,
        units: Vec<DispatchUnit>,
        command: DispatchCommand,
    ) -> Action {
        Action {
            player,
            seq,
            kind: ActionKind::Dispatch {
                request: DispatchRequest {
                    view,
                    units,
                    command,
                },
            },
        }
    }
    #[test]
    fn e211_actual_e210_volume_projection_rejects_antipodal_machine() {
        let (w, view, h) = actual();
        let c = context(&w).unwrap();
        let selected = select_visible(&c, view, UnitGroup::All, DVec2::ZERO, DVec2::ONE);
        assert!(
            selected
                .iter()
                .any(|p| p.id == DispatchUnit::Robot(RobotId(0)))
        );
        assert!(
            !selected
                .iter()
                .any(|p| p.id == DispatchUnit::Robot(RobotId(1)))
        );
        assert!(field_visible(&c, view, h));
        let back = c.robots.all[&RobotId(1)].pos;
        assert!(view.project(back).is_none());
        assert!(select_visible(&c, view, UnitGroup::Helpers, DVec2::ZERO, DVec2::ONE).is_empty());
        println!(
            "E211 real E210 orbit + Seed42 E98 front/back selected {} actual machines",
            selected.len()
        );
    }
    #[test]
    fn e211_authenticated_generation_conflict_and_no_fake_owner_confirmation() {
        let (mut w, view, h) = actual();
        let u = DispatchUnit::Robot(RobotId(0));
        let hidden = DispatchUnit::Robot(RobotId(1));
        w.resource_mut::<TickActions>().0 = vec![
            action(
                PlayerId::HOST,
                1,
                view,
                vec![u],
                DispatchCommand::Assign { fields: vec![h] },
            ),
            action(
                PlayerId::GUEST,
                1,
                view,
                vec![u, hidden],
                DispatchCommand::Assign { fields: vec![h] },
            ),
        ];
        prepare(&mut w);
        let a = w.resource::<DispatchAuthorization>();
        let order = OrderId {
            player: PlayerId::HOST,
            seq: 1,
        };
        assert!(a.permits(order, u, Some(h)));
        assert!(!a.permits(
            OrderId {
                player: PlayerId::GUEST,
                seq: 1
            },
            u,
            Some(h)
        ));
        assert!(!a.permits(order, hidden, Some(h)));
        assert_eq!(w.resource::<TickActions>().0.iter().filter(|a|matches!(a.kind,ActionKind::AssignRobot{robot:RobotId(0),hex:Some(x)} if x==h)).count(),1);
        // No machine owner ran: this test must NOT manufacture successful
        // work state. Confirmation requires actual Robot.hex/Fleet helper.
        assert!(w.resource::<Robots>().all[&RobotId(0)].hex.is_none());
        confirm(&mut w);
        let s = w.resource::<DispatchSnapshot>();
        assert!(s.jobs.is_empty());
        assert_eq!(
            s.receipts[&PlayerId::HOST].results[0].result,
            DispatchResult::RejectedByOwner
        );
        let guest = &s.receipts[&PlayerId::GUEST].results;
        assert!(
            guest
                .iter()
                .any(|r| r.unit == u && r.result == DispatchResult::Conflict)
        );
        assert!(
            guest
                .iter()
                .any(|r| r.unit == hidden && r.result == DispatchResult::Invisible)
        );
        assert!(w.resource::<DispatchAuthorization>().exact.is_empty());
        w.resource_mut::<TickActions>().0 = vec![
            Action {
                player: PlayerId::GUEST,
                seq: 2,
                kind: ActionKind::AssignRobot {
                    robot: RobotId(0),
                    hex: None,
                },
            },
            action(
                PlayerId::HOST,
                2,
                view,
                vec![u],
                DispatchCommand::Assign { fields: vec![h] },
            ),
        ];
        prepare(&mut w);
        confirm(&mut w);
        assert_eq!(
            w.resource::<DispatchSnapshot>().receipts[&PlayerId::HOST].results[0].result,
            DispatchResult::Conflict
        );
    }
    /// The actual registered owner plugins run in the same SimSet order as
    /// SessionPlugin. Only the authenticated TickActions input and frozen
    /// real Seed42 world are fixtures; no mock assignment implementation.
    fn actual_owner_app(mut w: World) -> App {
        let mut a = App::new();
        macro_rules! copy { ($($r:ty),* $(,)?) => { $( a.insert_resource(w.remove_resource::<$r>().unwrap()); )* }; }
        copy!(
            Balancing,
            PlanetGrid,
            IceWorld,
            Players,
            Robots,
            Fleet,
            Helpers,
            Role,
            SnapshotEpoch,
            TickActions
        );
        a.insert_resource(State::new(GameState::Playing))
            .insert_resource(InputMode::Play)
            .insert_resource(Time::<()>::default())
            .init_resource::<crate::economy::ledger::Ledger>()
            .init_resource::<crate::supply::placement::Buildings>()
            .init_resource::<crate::session::TickHits>()
            .configure_sets(
                FixedUpdate,
                (
                    SimSet::Movement,
                    SimSet::Systems,
                    SimSet::Tools,
                    SimSet::Thaw,
                    SimSet::Ledger,
                    SimSet::AfterThaw,
                    SimSet::Output,
                )
                    .chain(),
            )
            .add_plugins((
                super::super::robots::RobotsPlugin,
                super::super::drivers::DriversPlugin,
                DispatchPlugin,
            ));
        a
    }
    fn owner_tick(app: &mut App, actions: Vec<Action>) {
        app.world_mut().resource_mut::<TickActions>().0 = actions;
        app.world_mut().run_schedule(FixedUpdate);
        assert!(
            app.world()
                .resource::<DispatchAuthorization>()
                .exact
                .is_empty()
        );
    }
    fn actual_helper(w: &mut World, view: DispatchView, h: HexId) -> DispatchUnit {
        use crate::vehicles::fleet::Vehicle;
        // Real original E109 supports, either ground worker or hover rig.
        // Each candidate is actually visible and the existing full contact
        // preflight must pass; no synthetic flat world or route replacement.
        let c = context(w).unwrap();
        let contact = VolumeContact::new(c.grid, Some(c.ice)).unwrap();
        let anchor = c.ice.volume().unwrap().relief.start_direction();
        let surface = DepthSurface::new(c.grid, c.ice.volume().unwrap());
        let dirs: Vec<_> = [26., 30., 34., -26., -30., -34.]
            .into_iter()
            .map(|m| {
                crate::tools::use_tool::travel(
                    anchor,
                    anchor.any_orthonormal_vector(),
                    m,
                    c.grid.radius(),
                )
            })
            .collect();
        let mut candidates = Vec::new();
        for kind in [
            VehicleKind::Unimog,
            VehicleKind::Hovercraft,
            VehicleKind::Raumschiff,
        ] {
            for &d in &dirs {
                let f = d.any_orthonormal_vector();
                let Some(pos) = vehicle_parking_pose(&contact, kind, d, f) else {
                    continue;
                };
                if !view.visible(&surface, pos) || pos.distance(c.robots.all[&RobotId(0)].pos) < 10.
                {
                    continue;
                }
                let mut v = Vehicle {
                    id: VehicleId(0),
                    kind,
                    pos,
                    last_pos: pos,
                    forward: f,
                    speed: 0.,
                    breite_stufe: 0,
                    tempo_stufe: 0,
                    driver: None,
                    intent: DriveIntent::default(),
                    energy: 0.,
                    working: false,
                    flying: false,
                };
                v.energy = v.capacity(c.values);
                candidates.push(v);
            }
        }
        let u = DispatchUnit::Vehicle(VehicleId(0));
        for v in candidates {
            w.resource_mut::<Fleet>().all.insert(v.id, v);
            if reachable(&context(w).unwrap(), u, h).is_ok() {
                w.resource_mut::<Fleet>().next = 1;
                w.resource_mut::<Helpers>().owned = 1;
                return u;
            }
        }
        panic!("expected a real supported visible E109 worker for Seed42 target {h:?}");
    }

    #[test]
    fn e211_real_registered_owner_schedule_assign_pause_resume_recall_and_disconnect_stop() {
        let (mut w, view, h) = actual();
        let robot = DispatchUnit::Robot(RobotId(0));
        let helper = actual_helper(&mut w, view, h);
        let v = VehicleId(0);
        let mut app = actual_owner_app(w);
        let values = app.world().resource::<Balancing>().clone();
        let guest_hex = app.world().resource::<PlanetGrid>().hex_at(
            app.world()
                .resource::<Players>()
                .get(PlayerId::GUEST)
                .unwrap()
                .pose
                .pos
                .normalize(),
        );
        assert_ne!(
            guest_hex, h,
            "This must exercise the remote, not ordinary on-foot, permission"
        );
        let direct = |player, seq, kind| Action { player, seq, kind };
        let req = |player, seq, u, command| action(player, seq, view, vec![u], command);
        let assign = || DispatchCommand::Assign { fields: vec![h] };
        let receipt =
            |w: &World, p| w.resource::<DispatchSnapshot>().receipts[&p].results[0].result;
        owner_tick(
            &mut app,
            vec![
                direct(
                    PlayerId::GUEST,
                    1,
                    ActionKind::AssignRobot {
                        robot: RobotId(0),
                        hex: Some(h),
                    },
                ),
                direct(
                    PlayerId::GUEST,
                    2,
                    ActionKind::AssignDriver {
                        vehicle: v,
                        hex: Some(h),
                    },
                ),
            ],
        );
        assert_eq!(app.world().resource::<Robots>().all[&RobotId(0)].hex, None);
        assert!(app.world().resource::<Helpers>().assigned.is_empty());
        // True same-tick conflict on ONE field, different selected units.
        owner_tick(
            &mut app,
            vec![
                req(PlayerId::GUEST, 3, robot, assign()),
                req(PlayerId::HOST, 1, helper, assign()),
            ],
        );
        assert_eq!(
            app.world().resource::<Robots>().all[&RobotId(0)].hex,
            Some(h)
        );
        assert_eq!(
            receipt(app.world(), PlayerId::GUEST),
            DispatchResult::Accepted
        );
        assert_eq!(
            receipt(app.world(), PlayerId::HOST),
            DispatchResult::NoDistinctField
        );
        assert!(app.world().resource::<Helpers>().assigned.is_empty());
        owner_tick(
            &mut app,
            vec![req(PlayerId::GUEST, 4, robot, DispatchCommand::Pause)],
        );
        assert_eq!(app.world().resource::<Robots>().all[&RobotId(0)].hex, None);
        assert_eq!(
            receipt(app.world(), PlayerId::GUEST),
            DispatchResult::Paused
        );
        owner_tick(
            &mut app,
            vec![req(PlayerId::GUEST, 5, robot, DispatchCommand::Resume)],
        );
        assert_eq!(
            app.world().resource::<Robots>().all[&RobotId(0)].hex,
            Some(h)
        );
        owner_tick(
            &mut app,
            vec![req(PlayerId::GUEST, 6, robot, DispatchCommand::Recall)],
        );
        assert_eq!(app.world().resource::<Robots>().all[&RobotId(0)].hex, None);
        assert_eq!(
            receipt(app.world(), PlayerId::GUEST),
            DispatchResult::Recalled
        );
        // Existing direct player command wins even before remote group work
        // reaches owners; it is not replayed with the orbit authorization.
        owner_tick(
            &mut app,
            vec![
                req(PlayerId::HOST, 2, helper, assign()),
                direct(
                    PlayerId::GUEST,
                    7,
                    ActionKind::AssignDriver {
                        vehicle: v,
                        hex: None,
                    },
                ),
            ],
        );
        assert_eq!(
            receipt(app.world(), PlayerId::HOST),
            DispatchResult::Conflict
        );
        assert!(app.world().resource::<Helpers>().assigned.is_empty());
        owner_tick(&mut app, vec![req(PlayerId::GUEST, 8, helper, assign())]);
        assert_eq!(
            receipt(app.world(), PlayerId::GUEST),
            DispatchResult::Accepted
        );
        assert_eq!(app.world().resource::<Helpers>().assigned.get(&v), Some(&h));
        let car = &app.world().resource::<Fleet>().all[&v];
        assert_eq!(car.driver, Some(Driver::Helper));
        println!(
            "E211 real owner helpers assigned {:?} {:?} field={h:?} energy={}/{}",
            v,
            car.kind,
            car.energy,
            car.capacity(&values)
        );
        // Give the monitor its genuine best-distance baseline, without
        // simulation advance or any invented motion. Then a separated peer
        // is not permitted to submit another assignment, but the previously
        // authenticated job may safely release its existing helper.
        app.world_mut()
            .resource_mut::<IceWorld>()
            .volume_mut()
            .unwrap()
            .simulation_tick = 30;
        owner_tick(&mut app, vec![]);
        app.world_mut()
            .resource_mut::<Players>()
            .get_mut(PlayerId::GUEST)
            .unwrap()
            .connected = false;
        forget_player(app.world_mut(), PlayerId::GUEST);
        assert!(
            !app.world()
                .resource::<DispatchSnapshot>()
                .receipts
                .contains_key(&PlayerId::GUEST)
        );
        app.world_mut()
            .resource_mut::<IceWorld>()
            .volume_mut()
            .unwrap()
            .simulation_tick = 4500;
        owner_tick(&mut app, vec![req(PlayerId::GUEST, 9, robot, assign())]);
        assert_eq!(app.world().resource::<Robots>().all[&RobotId(0)].hex, None);
        assert_eq!(app.world().resource::<Helpers>().assigned.get(&v), None);
        assert_eq!(app.world().resource::<Fleet>().all[&v].driver, None);
        assert_eq!(
            app.world().resource::<DispatchSnapshot>().jobs[&helper].phase,
            JobPhase::Stalled
        );
        assert!(
            app.world()
                .resource::<TickActions>()
                .0
                .iter()
                .any(|a| a.player == PlayerId::GUEST
                    && a.seq == 8
                    && matches!(a.kind,ActionKind::AssignDriver{vehicle,hex:None} if vehicle==v))
        );
        assert_eq!(
            app.world()
                .resource::<crate::economy::ledger::Ledger>()
                .money,
            0.
        );
        assert_eq!(
            app.world()
                .resource::<IceWorld>()
                .volume()
                .unwrap()
                .removed_m3(),
            0.
        );
        // Rejoin with a new local sequence. Clear just the confirmed peer's
        // transient high-water; old accepted physical job remains stalled.
        app.world_mut()
            .resource_mut::<Players>()
            .get_mut(PlayerId::GUEST)
            .unwrap()
            .connected = true;
        forget_player(app.world_mut(), PlayerId::GUEST);
        owner_tick(
            &mut app,
            vec![req(PlayerId::GUEST, 1, helper, DispatchCommand::Resume)],
        );
        assert_eq!(app.world().resource::<Helpers>().assigned.get(&v), Some(&h));
        assert_eq!(
            receipt(app.world(), PlayerId::GUEST),
            DispatchResult::Accepted
        );
    }

    #[test]
    fn e211_exact_stall_stop_uses_existing_assignment_and_original_order_only() {
        let (mut w, view, h) = actual();
        let u = DispatchUnit::Robot(RobotId(0));
        let order = OrderId {
            player: PlayerId::HOST,
            seq: 1,
        };
        // Explicit fixture supplies an existing actual assignment; this is a
        // safety-stop proposal test, not a claim that remote owner ran.
        w.resource_mut::<Robots>()
            .all
            .get_mut(&RobotId(0))
            .unwrap()
            .hex = Some(h);
        w.resource_mut::<IceWorld>()
            .volume_mut()
            .unwrap()
            .simulation_tick = 4500;
        let c = context(&w).unwrap();
        let mut j = Job::new(order, h, Vec::new(), 0);
        j.best_distance = distance(
            c.robots.all[&RobotId(0)].pos,
            c.grid.center(h),
            c.grid.radius(),
        );
        j.work = c.ice.progress(h);
        let mut a = DispatchAuthority::default();
        a.jobs.insert(u, j);
        let mut auth = DispatchAuthorization::default();
        let mut generated = Vec::new();
        let mut free = 0;
        monitor(
            &c,
            Role::Host,
            &mut a,
            &mut auth,
            &mut generated,
            &mut BTreeSet::new(),
            &mut free,
        );
        assert!(matches!(
            generated.as_slice(),
            [Action {
                player: PlayerId::HOST,
                seq: 1,
                kind: ActionKind::AssignRobot {
                    robot: RobotId(0),
                    hex: None
                }
            }]
        ));
        assert!(auth.permits(order, u, None));
        assert_eq!(a.jobs[&u].view.phase, JobPhase::Active);
        assert!(
            a.pending[0]
                .job
                .as_ref()
                .is_some_and(|j| j.view.phase == JobPhase::Stalled)
        );
        // Disconnected() never produces a new target; malformed bounded wire
        // request cannot allocate an arbitrary-sized remote selection.
        let req = DispatchRequest {
            view,
            units: vec![u; MAX_GROUP + 1],
            command: DispatchCommand::Recall,
        };
        assert!(
            postcard::from_bytes::<DispatchRequest>(&postcard::to_stdvec(&req).unwrap()).is_err()
        );
    }
}
