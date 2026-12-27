//! E136: host-only virtual supply stock and game-terrain trailer support.
//!
//! No live defaults: imported trailer/vehicle authoring and a central host
//! adapter must explicitly enable this. Never use a preview cube or inferred
//! port as a production anchor. All quantities are existing in-game units.
use super::{gas::GasNetwork, placement::Buildings};
use crate::{
    balancing::Balancing,
    economy::{ledger::Ledger, research::ResearchState},
    game::home_base::HomeBase,
    planet::surface_query::{DepthSurface, segment_cast},
    session::{Players, Role, types::*},
    vehicles::{
        fleet::{Driver, Fleet, Vehicle, tangent},
        powertrain_parts::PowertrainState,
        terrain_contact::{
            ContactSpec, VolumeContact, parking_pose, support_frame, traverse_ground,
        },
    },
};
use bevy::{math::DVec3, prelude::Resource};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TrailerId(pub u32);

/// Ground-relative grant from the verified model importer, not a runtime
/// guessed mesh. Its three source paths and digests must match the imported
/// actual GLBs before the central adapter installs it.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthoredTrailer {
    pub asset_key: String,
    pub lod_paths: [String; 3],
    pub lod_sha256: [[u8; 32]; 3],
    pub contact: ContactSpec,
    pub body_radius_m: f64,
    pub hitch_local: DVec3,
    pub service_local: DVec3,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct TrailerAssets(Option<AuthoredTrailer>);

impl TrailerAssets {
    /// Trusted importer boundary: GLB, contact pivots, coupling geometry,
    /// animation markers and all LOD equivalences are verified externally.
    // Current source contains no reviewed trailer GLBs or required vehicle
    // coupling/service markers. No production constructor can promote arbitrary
    // caller-authored metadata. Retain the checked constructor for existing
    // isolated contact/stock tests; future actual importer must positively
    // authorize loaded model bytes and anchors before enabling it.
    #[cfg(test)]
    fn from_verified_import(asset: AuthoredTrailer) -> Result<Self, TrailerError> {
        let c = &asset.contact;
        let anchors = [asset.hitch_local, asset.service_local];
        let contact_extent = c.half_extent();
        let points_valid = (3..=16).contains(&c.aufstand_m.len())
            && c.aufstand_m.iter().flatten().all(|v| v.is_finite())
            && c.aufstand_m.iter().skip(2).any(|p| {
                let a = c.aufstand_m[0];
                let b = c.aufstand_m[1];
                ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])).abs() > 1e-8
            });
        if !valid_asset_key(&asset.asset_key)
            || asset.lod_paths.iter().any(|p| !valid_asset_path(p))
            || asset.lod_paths[0] == asset.lod_paths[1]
            || asset.lod_paths[1] == asset.lod_paths[2]
            || asset.lod_paths[0] == asset.lod_paths[2]
            || asset
                .lod_sha256
                .iter()
                .any(|hash| hash.iter().all(|b| *b == 0))
            || !finite_positive(asset.body_radius_m)
            || asset.body_radius_m > 50.
            || !points_valid
            || !contact_extent.is_finite()
            || contact_extent > asset.body_radius_m
            || c.schwebend
            || ![c.stufe_m, c.unebenheit_m, c.modell_breite_m]
                .into_iter()
                .all(finite_positive)
            || ![c.waten_m, c.abstand_m]
                .into_iter()
                .all(|v| v.is_finite() && v >= 0.)
            || !c.neigung_grad.is_finite()
            || !(0. ..89.).contains(&c.neigung_grad)
            || c.neigung_grad == 0.
            || !anchors
                .into_iter()
                .all(|a| a.is_finite() && a.y > 0. && a.length() <= asset.body_radius_m * 3.)
            || asset.hitch_local.z <= 0.
        {
            return Err(TrailerError::AssetUnavailable);
        }
        Ok(Self(Some(asset)))
    }
    pub fn get(&self) -> Option<&AuthoredTrailer> {
        self.0.as_ref()
    }
}
/// Honest native availability for the existing workshop card. No new UI
/// action, economy rule, model, or wire field is created on this baseline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailerAvailability {
    NoReviewedTrailerAndPorts,
}
pub(crate) fn availability() -> TrailerAvailability {
    TrailerAvailability::NoReviewedTrailerAndPorts
}
#[cfg(test)]
fn valid_asset_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}
#[cfg(test)]
fn valid_asset_path(path: &str) -> bool {
    path.starts_with("models/")
        && path.ends_with(".glb")
        && !path.contains('\\')
        && !path.contains(':')
        && path
            .split('/')
            .all(|c| !c.is_empty() && c != "." && c != "..")
}

/// E133/E135 render/import adapter. A missing, occupied or otherwise
/// incompatible actual authored game anchor must return None. No inferred
/// vehicle positions or autogenerated hose endpoints.
pub trait TrailerPorts {
    fn rear_hitch(&self, vehicle: &Vehicle, contact: &VolumeContact<'_>) -> Option<DVec3>;
    fn service_port(&self, vehicle: &Vehicle, contact: &VolumeContact<'_>) -> Option<DVec3>;
    /// Genuine imported network service connector, selected by actual tap
    /// identity (not nearest geometry). Absence cannot make a fake hose.
    fn network_service_port(
        &self,
        _tap: BuildingId,
        _buildings: &Buildings,
        _contact: &VolumeContact<'_>,
    ) -> Option<DVec3> {
        None
    }
}

/// Future frozen game tuning; no values are invented or installed here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrailerRules {
    pub price: f64,
    pub capacity_l: f64,
    pub transfer_l_s: f64,
    pub reach_m: f64,
    pub attach_m: f64,
    pub link_limit_m: f64,
    pub follow_m_s: f64,
    pub loaded_speed_factor: f64,
    pub turn_rad_s: f64,
    pub service_speed_m_s: f64,
    pub service_radius_m: f64,
    pub clearance_m: f64,
    pub max_trailers: u32,
}
impl TrailerRules {
    pub fn valid(&self) -> bool {
        self.price.is_finite()
            && self.price >= 0.
            && [
                self.capacity_l,
                self.transfer_l_s,
                self.reach_m,
                self.attach_m,
                self.link_limit_m,
                self.follow_m_s,
                self.loaded_speed_factor,
                self.turn_rad_s,
                self.service_speed_m_s,
                self.service_radius_m,
                self.clearance_m,
            ]
            .into_iter()
            .all(finite_positive)
            && self.capacity_l <= 1e9
            && self.transfer_l_s <= 1e9
            && self.link_limit_m >= self.attach_m
            && self.loaded_speed_factor <= 1.
            && self.follow_m_s <= 100.
            && self.turn_rad_s <= std::f64::consts::TAU * 10.
            && (1..=128).contains(&self.max_trailers)
    }
}
fn finite_positive(v: f64) -> bool {
    v.is_finite() && v > 0.
}

/// A compensated stock retains low-order units rather than silently granting
/// or destroying a rounded-away transfer. Bound checks use conservative sums.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Stock {
    hi: f64,
    lo: f64,
}
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let v = s - a;
    (s, (a - (s - v)) + (b - v))
}
fn down(v: f64) -> f64 {
    if v > 0. {
        f64::from_bits(v.to_bits() - 1)
    } else {
        0.
    }
}
fn up(v: f64) -> f64 {
    if v >= 0. {
        f64::from_bits(v.to_bits() + 1)
    } else {
        0.
    }
}
impl Stock {
    fn add(&mut self, value: f64) {
        let (s, e) = two_sum(self.hi, value);
        let (hi, lo) = two_sum(s, self.lo + e);
        self.hi = hi;
        self.lo = lo;
    }
    fn value(self) -> f64 {
        self.hi + self.lo
    }
    fn available(self) -> f64 {
        let (v, e) = two_sum(self.hi, self.lo);
        if e < 0. { down(v) } else { v.max(0.) }
    }
    fn remaining(self, capacity: f64) -> f64 {
        let mut r = Self {
            hi: capacity,
            lo: 0.,
        };
        r.add(-self.hi);
        r.add(-self.lo);
        r.available()
    }
    fn valid(self, capacity: f64) -> bool {
        self.hi.is_finite()
            && self.lo.is_finite()
            && self.hi >= 0.
            && two_sum(self.hi, self.lo) == (self.hi, self.lo)
            && (self.hi > 0. || self.lo >= 0.)
            && (self.hi < capacity || (self.hi == capacity && self.lo <= 0.))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coupling {
    pub tractor: VehicleId,
    pub player: PlayerId,
    pub epoch: u64,
}
#[derive(Clone, Debug)]
struct Trailer {
    id: TrailerId,
    pos: DVec3,
    forward: DVec3,
    stock: Stock,
    coupled: Option<Coupling>,
    last_pos: DVec3,
    speed: f64,
    used: Stock,
}
#[derive(Clone, Debug, PartialEq)]
pub struct TrailerView {
    pub id: TrailerId,
    pub pos: DVec3,
    pub forward: DVec3,
    pub stock_l: f64,
    pub fill_fraction: f64,
    pub coupling: Option<Coupling>,
    pub speed: f64,
    pub hitch: DVec3,
    pub service: DVec3,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrailerRecord {
    pub id: TrailerId,
    pub pos: DVec3,
    pub forward: DVec3,
    stock: Stock,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrailerSnapshot {
    pub asset_key: String,
    pub lod_sha256: [[u8; 32]; 3],
    pub rules: TrailerRules,
    pub next: u32,
    pub items: Vec<TrailerRecord>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrailerAction {
    Purchase {
        direction: DVec3,
        forward: DVec3,
    },
    Couple {
        trailer: TrailerId,
        tractor: VehicleId,
    },
    Uncouple {
        trailer: TrailerId,
    },
    Fill {
        trailer: TrailerId,
        wanted_l: f64,
    },
    Supply {
        trailer: TrailerId,
        target: VehicleId,
        wanted_l: f64,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailerError {
    Unauthorized,
    OldEpoch,
    StaleOrder,
    InvalidTick,
    InvalidRules,
    AssetUnavailable,
    Missing,
    OutOfReach,
    UnsafeGround,
    Overlap,
    Occupied,
    Moving,
    NoPort,
    NoSupply,
    InvalidAmount,
    NoFunds,
    Duplicate,
    InvalidSnapshot,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrailerOutcome {
    Rejected(TrailerError),
    Purchased(TrailerId),
    Coupled(TrailerId),
    Released(TrailerId),
    Filled {
        trailer: TrailerId,
        delivered_l: f64,
    },
    Supplied {
        trailer: TrailerId,
        target: VehicleId,
        delivered_l: f64,
        rounding_l: f64,
    },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrailerReceipt {
    pub order: OrderId,
    pub peer_generation: u64,
    pub action: TrailerAction,
    pub outcome: TrailerOutcome,
    pub replayed: bool,
}
/// Only an authenticated host connection lifecycle can create this handle.
/// Sequence numbers can restart only on an explicitly newer real connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrailerPeer {
    player: PlayerId,
    epoch: u64,
    generation: u64,
}
#[derive(Clone, Copy, Debug)]
struct PeerState {
    generation: u64,
    connected: bool,
}
#[derive(Clone, Debug, PartialEq)]
struct FrozenContract {
    asset: AuthoredTrailer,
    rules: TrailerRules,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TransferPeer {
    Network {
        source: BuildingId,
        tap: BuildingId,
        network_position: DVec3,
        authored_connector: Option<DVec3>,
    },
    Vehicle {
        target: VehicleId,
        authored_connector: DVec3,
    },
}
/// Pure actual confirmed service presentation metadata, not save/wire data.
/// A network tap's ground/reference position is never an invented hose end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrailerTransferView {
    pub trailer: TrailerId,
    pub epoch: u64,
    pub tick: u64,
    pub order: OrderId,
    pub peer_generation: u64,
    pub actual_l: f64,
    pub rounding_l: f64,
    pub trailer_port: DVec3,
    pub peer: TransferPeer,
}
impl TrailerTransferView {
    /// Both positions must be real authored service ports. Fill and delivery
    /// use opposite endpoints; caller can hide if a later visual sweep fails.
    pub fn hose_endpoints(&self) -> Option<(DVec3, DVec3)> {
        match self.peer {
            TransferPeer::Network {
                authored_connector: Some(port),
                ..
            } => Some((port, self.trailer_port)),
            TransferPeer::Vehicle {
                authored_connector, ..
            } => Some((self.trailer_port, authored_connector)),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrailerTick {
    pub epoch: u64,
    pub tick: u64,
    pub dt: f64,
}

/// Only core host schedule constructs this from authoritative ECS resources,
/// including its same GasNetwork that supplies the existing direct sinks.
pub struct TrailerWorld<'a, 'terrain> {
    pub contact: &'a VolumeContact<'terrain>,
    pub home: &'a HomeBase,
    pub values: &'a Balancing,
    pub players: &'a Players,
    pub fleet: &'a mut Fleet,
    pub buildings: &'a Buildings,
    pub gas: &'a mut GasNetwork,
    pub ledger: &'a mut Ledger,
    pub research: Option<&'a ResearchState>,
    pub powertrain: Option<&'a PowertrainState>,
    pub assets: &'a TrailerAssets,
    pub ports: &'a dyn TrailerPorts,
}

#[derive(Resource, Default)]
pub struct TrailerFleet {
    all: BTreeMap<TrailerId, Trailer>,
    next: u32,
    epoch: Option<u64>,
    tick: Option<TrailerTick>,
    last_follow_tick: Option<u64>,
    last_order: BTreeMap<PlayerId, TrailerReceipt>,
    peers: BTreeMap<PlayerId, PeerState>,
    frozen: Option<FrozenContract>,
    transfers: Vec<TrailerTransferView>,
}
fn world_point(
    contact: &VolumeContact<'_>,
    spec: &ContactSpec,
    pos: DVec3,
    forward: DVec3,
    local: DVec3,
) -> Option<DVec3> {
    let frame = support_frame(contact, spec, pos, forward)?;
    if frame.obstruction(spec).is_some()
        || (pos.length() - frame.radius_m - spec.abstand_m).abs() > 1e-5
    {
        return None;
    }
    let n = frame.normal;
    let f = tangent(forward, n);
    let absolute = pos + n * local.y + f.cross(n).normalize_or(DVec3::X) * local.x + f * local.z;
    absolute.is_finite().then_some(absolute)
}
fn finite_pose(pos: DVec3, forward: DVec3) -> bool {
    pos.is_finite()
        && pos.length() > 0.
        && forward.is_finite()
        && (forward.length_squared() - 1.).abs() < 1e-6
        && pos.normalize().dot(forward).abs() < 1e-6
}
fn stationary(v: &Vehicle, rules: &TrailerRules) -> bool {
    !v.flying && !v.intent.fly && v.speed.is_finite() && v.speed.abs() <= rules.service_speed_m_s
}
fn current_driver(world: &TrailerWorld<'_, '_>, id: PlayerId, v: &Vehicle) -> bool {
    world
        .players
        .get(id)
        .is_some_and(|p| p.connected && p.vehicle == Some(v.id))
        && v.driver == Some(Driver::Player(id))
}
fn actor_position(world: &TrailerWorld<'_, '_>, actor: PlayerId) -> Option<DVec3> {
    let p = world.players.get(actor).filter(|p| p.connected)?;
    let pos = match p.vehicle {
        Some(id) => {
            let v = world.fleet.all.get(&id)?;
            if !current_driver(world, actor, v) || v.flying || v.intent.fly {
                return None;
            }
            v.pos
        }
        None => p.pose.pos,
    };
    (pos.is_finite() && pos.length() > 0.).then_some(pos)
}
fn clear_line(world: &TrailerWorld<'_, '_>, a: DVec3, b: DVec3) -> bool {
    matches!(
        segment_cast(
            &DepthSurface::new(world.contact.grid, world.contact.volume),
            a,
            b
        ),
        Ok(None)
    )
}
fn surface_distance(a: DVec3, b: DVec3, r: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * r
}
fn body_overlap(a: DVec3, ra: f64, b: DVec3, rb: f64, r: f64) -> bool {
    !a.is_finite()
        || !b.is_finite()
        || !ra.is_finite()
        || !rb.is_finite()
        || surface_distance(a, b, r) < ra + rb
}

impl TrailerFleet {
    /// New session/rejoin generation never inherits a connected hose/link,
    /// transient request IDs or unused delivery budget. Owned stock remains.
    pub fn begin_epoch(&mut self, role: Role, epoch: u64) -> bool {
        if role == Role::Guest || self.epoch.is_some_and(|old| epoch <= old) {
            return false;
        }
        self.epoch = Some(epoch);
        self.tick = None;
        self.last_follow_tick = None;
        self.last_order.clear();
        self.peers.clear();
        self.transfers.clear();
        for t in self.all.values_mut() {
            t.coupled = None;
            t.speed = 0.;
            t.used = Stock::default();
            t.last_pos = t.pos;
        }
        true
    }
    pub fn disconnect(&mut self, role: Role, player: PlayerId) {
        if role == Role::Guest {
            return;
        }
        // Keep the generation floor until an explicitly newer verified
        // connection is installed. No transient hose survives loss.
        if let Some(peer) = self.peers.get_mut(&player) {
            peer.connected = false;
        }
        // Cosmetic connections are cheap to rebuild on their next real
        // delivery; don't leave another player's hose on a lost endpoint.
        self.transfers.clear();
        for t in self.all.values_mut() {
            if t.coupled.is_some_and(|c| c.player == player) {
                t.coupled = None;
                t.speed = 0.;
            }
        }
    }
    /// Host must call only after the actual authenticated local/remote
    /// connection generation and ordinary ledger order reset were installed.
    /// This does not reset Ledger orders or permit a guest to mint a lease.
    pub(crate) fn admit_peer(
        &mut self,
        role: Role,
        player: PlayerId,
        generation: u64,
    ) -> Result<TrailerPeer, TrailerError> {
        let epoch = self.epoch.ok_or(TrailerError::OldEpoch)?;
        if role == Role::Guest
            || generation == 0
            || (role == Role::Solo && player != PlayerId::HOST)
        {
            return Err(TrailerError::Unauthorized);
        }
        if self
            .peers
            .get(&player)
            .is_some_and(|p| generation <= p.generation)
        {
            return Err(TrailerError::StaleOrder);
        }
        self.disconnect(role, player);
        self.last_order.remove(&player);
        self.peers.insert(
            player,
            PeerState {
                generation,
                connected: true,
            },
        );
        Ok(TrailerPeer {
            player,
            epoch,
            generation,
        })
    }
    fn contract_matches(&self, rules: &TrailerRules, assets: &TrailerAssets) -> bool {
        self.frozen
            .as_ref()
            .is_some_and(|f| f.rules == *rules && assets.get() == Some(&f.asset))
    }
    fn bind_contract(
        &mut self,
        rules: &TrailerRules,
        assets: &TrailerAssets,
    ) -> Result<(), TrailerError> {
        if !rules.valid() {
            return Err(TrailerError::InvalidRules);
        }
        let asset = assets.get().ok_or(TrailerError::AssetUnavailable)?;
        if self.frozen.is_none() {
            self.frozen = Some(FrozenContract {
                asset: asset.clone(),
                rules: rules.clone(),
            });
        }
        if !self.contract_matches(rules, assets) {
            return Err(TrailerError::InvalidRules);
        }
        Ok(())
    }
    fn record_transfer(&mut self, view: TrailerTransferView) {
        const MAX_TRANSFER_VIEWS: usize = 32;
        // Presentation cap does not affect accepted physical in-game stock.
        if self.transfers.len() == MAX_TRANSFER_VIEWS {
            self.transfers.remove(0);
        }
        self.transfers.push(view);
    }
    pub fn confirmed_transfers(&self) -> impl Iterator<Item = &TrailerTransferView> {
        self.transfers.iter()
    }
    fn prepare_tick(&mut self, role: Role, tick: TrailerTick) -> Result<(), TrailerError> {
        if role == Role::Guest {
            return Err(TrailerError::Unauthorized);
        }
        if self.epoch != Some(tick.epoch) {
            return Err(TrailerError::OldEpoch);
        }
        if !finite_positive(tick.dt)
            || tick.dt > 1.
            || self.tick.is_some_and(|old| {
                tick.tick < old.tick
                    || (tick.tick == old.tick && tick.dt.to_bits() != old.dt.to_bits())
            })
        {
            return Err(TrailerError::InvalidTick);
        }
        if self.tick.is_none_or(|old| tick.tick > old.tick) {
            for t in self.all.values_mut() {
                t.used = Stock::default();
            }
            self.tick = Some(tick);
            self.transfers.clear();
        }
        Ok(())
    }
    fn clear_pose(
        &self,
        except: Option<TrailerId>,
        pos: DVec3,
        asset: &AuthoredTrailer,
        rules: &TrailerRules,
        world: &TrailerWorld<'_, '_>,
    ) -> bool {
        self.clear_pose_at(except, pos, asset, rules, world, None)
    }
    fn clear_pose_at(
        &self,
        except: Option<TrailerId>,
        pos: DVec3,
        asset: &AuthoredTrailer,
        rules: &TrailerRules,
        world: &TrailerWorld<'_, '_>,
        moving: Option<(VehicleId, DVec3)>,
    ) -> bool {
        let r = world.contact.grid.radius();
        let rr = asset.body_radius_m + rules.clearance_m;
        if world.home.reserves_surface(pos, rr) {
            return false;
        }
        if world.fleet.all.values().any(|v| {
            !v.flying
                && body_overlap(
                    pos,
                    rr,
                    moving.filter(|m| m.0 == v.id).map_or(v.pos, |m| m.1),
                    v.kind.hull_radius_m(),
                    r,
                )
        }) {
            return false;
        }
        if self
            .all
            .values()
            .any(|t| Some(t.id) != except && body_overlap(pos, rr, t.pos, asset.body_radius_m, r))
        {
            return false;
        }
        if world.players.0.iter().any(|p| {
            p.connected && p.vehicle.is_none() && body_overlap(pos, rr, p.pose.pos, 0.3, r)
        }) {
            return false;
        }
        !world.buildings.all.values().any(|b| {
            let key = match b.kind {
                BuildKind::Gasanschluss { .. } => "gasanschluss",
                BuildKind::Pipeline { .. } => "pipeline",
                BuildKind::Speicher => "speicher",
                BuildKind::Solarzelle { .. } => "solarzelle",
            };
            let extent = world
                .contact
                .profile()
                .strata
                .fahrwerk
                .fundamente
                .get(key)
                .map(|s| s.half_extent());
            extent.is_none_or(|e| body_overlap(pos, rr, b.pos, e, r))
        })
    }
    fn near_trailer(
        &self,
        world: &TrailerWorld<'_, '_>,
        actor: PlayerId,
        id: TrailerId,
        rules: &TrailerRules,
    ) -> Result<&Trailer, TrailerError> {
        let t = self.all.get(&id).ok_or(TrailerError::Missing)?;
        let p = actor_position(world, actor).ok_or(TrailerError::Unauthorized)?;
        if p.distance(t.pos) > rules.reach_m {
            return Err(TrailerError::OutOfReach);
        }
        Ok(t)
    }
    /// Serial typed host actions; authentication comes from the existing
    /// authoritative action dispatcher, not a guest-provided role or player.
    pub fn request(
        &mut self,
        role: Role,
        peer: TrailerPeer,
        order: OrderId,
        tick: TrailerTick,
        action: TrailerAction,
        rules: &TrailerRules,
        world: &mut TrailerWorld<'_, '_>,
    ) -> TrailerReceipt {
        let actor = peer.player;
        let reject = |e| TrailerReceipt {
            order,
            peer_generation: peer.generation,
            action,
            outcome: TrailerOutcome::Rejected(e),
            replayed: false,
        };
        if role == Role::Guest
            || peer.epoch != tick.epoch
            || !self
                .peers
                .get(&actor)
                .is_some_and(|p| p.connected && p.generation == peer.generation)
            || actor != order.player
            || (role == Role::Solo && actor != PlayerId::HOST)
            || actor_position(world, actor).is_none()
        {
            return reject(TrailerError::Unauthorized);
        }
        if self.epoch != Some(tick.epoch) {
            return reject(TrailerError::OldEpoch);
        }
        if order.seq == 0 {
            return reject(TrailerError::StaleOrder);
        }
        if let Some(old) = self.last_order.get(&actor) {
            if old.order.seq == order.seq {
                if old.action != action || old.peer_generation != peer.generation {
                    return reject(TrailerError::Duplicate);
                }
                return TrailerReceipt {
                    replayed: true,
                    ..*old
                };
            }
            if old.order.seq > order.seq {
                return reject(TrailerError::StaleOrder);
            }
        }
        if !rules.valid() {
            return reject(TrailerError::InvalidRules);
        }
        if self.frozen.is_some() && !self.contract_matches(rules, world.assets) {
            return reject(if world.assets.get().is_none() {
                TrailerError::AssetUnavailable
            } else {
                TrailerError::InvalidRules
            });
        }
        if !finite_positive(tick.dt)
            || tick.dt > 1.
            || self.tick.is_some_and(|t| {
                tick.tick < t.tick || (tick.tick == t.tick && tick.dt.to_bits() != t.dt.to_bits())
            })
        {
            return reject(TrailerError::InvalidTick);
        }
        let result = self
            .bind_contract(rules, world.assets)
            .and_then(|_| self.prepare_tick(role, tick))
            .and_then(|_| self.apply(peer, order, tick, action, rules, world));
        let receipt = TrailerReceipt {
            order,
            peer_generation: peer.generation,
            action,
            outcome: result.unwrap_or_else(TrailerOutcome::Rejected),
            replayed: false,
        };
        self.last_order.insert(actor, receipt);
        receipt
    }
    fn apply(
        &mut self,
        peer: TrailerPeer,
        order: OrderId,
        tick: TrailerTick,
        action: TrailerAction,
        rules: &TrailerRules,
        world: &mut TrailerWorld<'_, '_>,
    ) -> Result<TrailerOutcome, TrailerError> {
        let actor = peer.player;
        let asset = world.assets.get().ok_or(TrailerError::AssetUnavailable)?;
        use TrailerAction::*;
        match action {
            Purchase { direction, forward } => {
                let d = direction
                    .try_normalize()
                    .filter(|_| direction.is_finite())
                    .ok_or(TrailerError::UnsafeGround)?;
                if !forward.is_finite() || forward.length_squared() < 1e-12 {
                    return Err(TrailerError::UnsafeGround);
                }
                let f = tangent(forward, d);
                let pos = parking_pose(world.contact, &asset.contact, d, f)
                    .ok_or(TrailerError::UnsafeGround)?;
                if actor_position(world, actor)
                    .ok_or(TrailerError::Unauthorized)?
                    .distance(pos)
                    > rules.reach_m
                {
                    return Err(TrailerError::OutOfReach);
                }
                if self.all.len() >= rules.max_trailers as usize {
                    return Err(TrailerError::Occupied);
                }
                if !self.clear_pose(None, pos, asset, rules, world) {
                    return Err(TrailerError::Overlap);
                }
                let id = TrailerId(self.next);
                let next = self.next.checked_add(1).ok_or(TrailerError::Occupied)?;
                if self.all.contains_key(&id) {
                    return Err(TrailerError::Duplicate);
                }
                world.ledger.buy(order, rules.price).map_err(|e| {
                    if e == crate::economy::ledger::BuyError::Duplicate {
                        TrailerError::Duplicate
                    } else {
                        TrailerError::NoFunds
                    }
                })?;
                self.next = next;
                self.all.insert(
                    id,
                    Trailer {
                        id,
                        pos,
                        forward: f,
                        stock: Stock::default(),
                        coupled: None,
                        last_pos: pos,
                        speed: 0.,
                        used: Stock::default(),
                    },
                );
                Ok(TrailerOutcome::Purchased(id))
            }
            Couple { trailer, tractor } => {
                let t = self.near_trailer(world, actor, trailer, rules)?;
                let v = world.fleet.all.get(&tractor).ok_or(TrailerError::Missing)?;
                if !current_driver(world, actor, v) {
                    return Err(TrailerError::Unauthorized);
                }
                if !stationary(v, rules) || !finite_pose(v.pos, v.forward) {
                    return Err(TrailerError::Moving);
                }
                if t.coupled.is_some()
                    || self
                        .all
                        .values()
                        .any(|t| t.coupled.is_some_and(|c| c.tractor == tractor))
                {
                    return Err(TrailerError::Occupied);
                }
                let a = world
                    .ports
                    .rear_hitch(v, world.contact)
                    .ok_or(TrailerError::NoPort)?;
                let b = world_point(
                    world.contact,
                    &asset.contact,
                    t.pos,
                    t.forward,
                    asset.hitch_local,
                )
                .ok_or(TrailerError::UnsafeGround)?;
                if !a.is_finite()
                    || a.distance(b) > rules.attach_m
                    || v.forward.dot(t.forward) <= 0.5
                    || !clear_line(world, a, b)
                {
                    return Err(TrailerError::UnsafeGround);
                }
                if !self.clear_pose(Some(trailer), t.pos, asset, rules, world) {
                    return Err(TrailerError::Overlap);
                }
                self.all.get_mut(&trailer).unwrap().coupled = Some(Coupling {
                    tractor,
                    player: actor,
                    epoch: tick.epoch,
                });
                Ok(TrailerOutcome::Coupled(trailer))
            }
            Uncouple { trailer } => {
                let t = self.near_trailer(world, actor, trailer, rules)?;
                let c = t.coupled.ok_or(TrailerError::Missing)?;
                let v = world
                    .fleet
                    .all
                    .get(&c.tractor)
                    .ok_or(TrailerError::Missing)?;
                if c.player != actor || !current_driver(world, actor, v) {
                    return Err(TrailerError::Unauthorized);
                }
                if !stationary(v, rules) || t.speed > rules.service_speed_m_s {
                    return Err(TrailerError::Moving);
                }
                if parking_pose(world.contact, &asset.contact, t.pos, t.forward)
                    .is_none_or(|p| p.distance(t.pos) > 1e-5)
                {
                    return Err(TrailerError::UnsafeGround);
                }
                let t = self.all.get_mut(&trailer).unwrap();
                t.coupled = None;
                t.speed = 0.;
                self.transfers.retain(|v| v.trailer != trailer);
                Ok(TrailerOutcome::Released(trailer))
            }
            Fill { trailer, wanted_l } => {
                let t = self.near_trailer(world, actor, trailer, rules)?;
                if !finite_positive(wanted_l) {
                    return Err(TrailerError::InvalidAmount);
                }
                self.check_service(t, world, rules)?;
                if !t.stock.valid(rules.capacity_l) {
                    return Err(TrailerError::InvalidSnapshot);
                }
                let want = wanted_l
                    .min(t.stock.remaining(rules.capacity_l))
                    .min(t.used.remaining(rules.transfer_l_s * tick.dt));
                if !finite_positive(want) {
                    return Err(TrailerError::NoSupply);
                }
                let port = world_point(
                    world.contact,
                    &asset.contact,
                    t.pos,
                    t.forward,
                    asset.service_local,
                )
                .ok_or(TrailerError::UnsafeGround)?;
                // Original GasNetwork chooses a real tap and consumes its
                // shared per-tick budget, also including existing vehicles.
                let delivery = world
                    .gas
                    .request_at_receipt(world.buildings, world.values, port, want, tick.dt, true)
                    .ok_or(TrailerError::NoSupply)?;
                let got = delivery.delivered_l;
                // The authoritative API only returns a finite positive
                // delivery <= requested quantity; never drop a booked unit
                // after commit by performing another fallible allocation.
                debug_assert!(finite_positive(got) && got <= want);
                let t = self.all.get_mut(&trailer).unwrap();
                t.stock.add(got);
                t.used.add(got);
                // The actual selected tap and root are now available from the
                // very same single transaction, even if a different port
                // happened to be nearer. A missing named port stays invisible.
                let connector = world
                    .ports
                    .network_service_port(delivery.tap, world.buildings, world.contact)
                    .filter(|p| {
                        p.is_finite()
                            && p.length() > 0.
                            && p.distance(port) <= rules.service_radius_m
                            && clear_line(world, port, *p)
                    });
                self.record_transfer(TrailerTransferView {
                    trailer,
                    epoch: tick.epoch,
                    tick: tick.tick,
                    order,
                    peer_generation: peer.generation,
                    actual_l: got,
                    rounding_l: 0.,
                    trailer_port: port,
                    peer: TransferPeer::Network {
                        source: delivery.source,
                        tap: delivery.tap,
                        network_position: delivery.position,
                        authored_connector: connector,
                    },
                });
                Ok(TrailerOutcome::Filled {
                    trailer,
                    delivered_l: got,
                })
            }
            Supply {
                trailer,
                target,
                wanted_l,
            } => {
                let t = self.near_trailer(world, actor, trailer, rules)?;
                if !finite_positive(wanted_l) {
                    return Err(TrailerError::InvalidAmount);
                }
                self.check_service(t, world, rules)?;
                if !t.stock.valid(rules.capacity_l) {
                    return Err(TrailerError::InvalidSnapshot);
                }
                let v = world.fleet.all.get(&target).ok_or(TrailerError::Missing)?;
                if v.settings(world.values).tank_l.is_none() {
                    return Err(TrailerError::NoSupply);
                }
                if !stationary(v, rules) {
                    return Err(TrailerError::Moving);
                }
                let cap = v
                    .capacity_upgraded(world.values, world.research, world.powertrain)
                    .map_err(|_| TrailerError::InvalidRules)?;
                if !finite_positive(cap)
                    || !v.energy.is_finite()
                    || v.energy < 0.
                    || v.energy >= cap
                {
                    return Err(TrailerError::NoSupply);
                }
                let a = world_point(
                    world.contact,
                    &asset.contact,
                    t.pos,
                    t.forward,
                    asset.service_local,
                )
                .ok_or(TrailerError::UnsafeGround)?;
                let b = world
                    .ports
                    .service_port(v, world.contact)
                    .ok_or(TrailerError::NoPort)?;
                if !b.is_finite()
                    || a.distance(b) > rules.service_radius_m
                    || !clear_line(world, a, b)
                {
                    return Err(TrailerError::OutOfReach);
                }
                let limit = wanted_l
                    .min(t.stock.available())
                    .min(t.used.remaining(rules.transfer_l_s * tick.dt));
                if !finite_positive(limit) {
                    return Err(TrailerError::NoSupply);
                }
                let old = v.energy;
                let mut next = (old + limit).min(cap);
                let mut transfer = two_sum(next, -old);
                // A rounded-up f64 tank value must not promise extra units.
                let bound = |pair: (f64, f64)| if pair.1 > 0. { up(pair.0) } else { pair.0 };
                if bound(transfer) > limit {
                    next = down(next);
                    transfer = two_sum(next, -old);
                }
                if next <= old || bound(transfer) > limit || !finite_positive(transfer.0) {
                    return Err(TrailerError::NoSupply);
                }
                let t = self.all.get_mut(&trailer).unwrap();
                t.stock.add(-transfer.0);
                t.stock.add(-transfer.1);
                t.used.add(transfer.0);
                t.used.add(transfer.1);
                world.fleet.all.get_mut(&target).unwrap().energy = next;
                self.record_transfer(TrailerTransferView {
                    trailer,
                    epoch: tick.epoch,
                    tick: tick.tick,
                    order,
                    peer_generation: peer.generation,
                    actual_l: transfer.0,
                    rounding_l: transfer.1,
                    trailer_port: a,
                    peer: TransferPeer::Vehicle {
                        target,
                        authored_connector: b,
                    },
                });
                Ok(TrailerOutcome::Supplied {
                    trailer,
                    target,
                    delivered_l: transfer.0,
                    rounding_l: transfer.1,
                })
            }
        }
    }
    fn check_service(
        &self,
        t: &Trailer,
        world: &TrailerWorld<'_, '_>,
        rules: &TrailerRules,
    ) -> Result<(), TrailerError> {
        if t.speed > rules.service_speed_m_s {
            return Err(TrailerError::Moving);
        }
        let asset = world.assets.get().ok_or(TrailerError::AssetUnavailable)?;
        if parking_pose(world.contact, &asset.contact, t.pos, t.forward)
            .is_none_or(|p| p.distance(t.pos) > 1e-5)
        {
            return Err(TrailerError::UnsafeGround);
        }

        if let Some(c) = t.coupled {
            let v = world
                .fleet
                .all
                .get(&c.tractor)
                .ok_or(TrailerError::Missing)?;
            if c.epoch != self.epoch.unwrap_or_default()
                || !current_driver(world, c.player, v)
                || !stationary(v, rules)
            {
                return Err(TrailerError::Moving);
            }
            if world.ports.rear_hitch(v, world.contact).is_none() {
                return Err(TrailerError::NoPort);
            }
        }
        Ok(())
    }
    /// Once after ordinary vehicle movement. A rejected sweep never changes
    /// the tractor or stock. Detaching preserves the last supported pose;
    /// production must preview the candidate tractor movement first to avoid
    /// a tractor moving into a stationary linked trailer (see E136 handoff).
    pub fn advance(
        &mut self,
        role: Role,
        tick: TrailerTick,
        rules: &TrailerRules,
        world: &TrailerWorld<'_, '_>,
    ) -> Vec<(TrailerId, TrailerError)> {
        if role == Role::Guest
            || self.prepare_tick(role, tick).is_err()
            || self.last_follow_tick.is_some_and(|old| tick.tick <= old)
        {
            return Vec::new();
        }
        if !self.all.is_empty() && (!rules.valid() || !self.contract_matches(rules, world.assets)) {
            // Revoked asset/rules never move or refill an existing stock.
            // Keep it recoverable for a later verified import; only links end.
            let mut lost = Vec::new();
            for t in self.all.values_mut() {
                if t.coupled.take().is_some() {
                    lost.push((t.id, TrailerError::InvalidRules));
                }
                t.speed = 0.;
            }
            self.transfers.clear();
            return lost;
        }
        self.last_follow_tick = Some(tick.tick);
        let ids = self.all.keys().copied().collect::<Vec<_>>();
        let mut broken = Vec::new();
        for id in ids {
            let Some(t) = self.all.get(&id).cloned() else {
                continue;
            };
            let Some(c) = t.coupled else {
                // A thaw below a parked trailer uses the same bounded radial
                // settling path as other grounded game entities. It cannot
                // serve while unsupported; never snap it across a rim.
                if let Some(asset) = world.assets.get() {
                    let result = traverse_ground(
                        world.contact,
                        &asset.contact,
                        t.pos,
                        t.forward,
                        t.pos,
                        t.forward,
                        tick.dt,
                        world.contact.profile().strata.fahrwerk.absinken_m_pro_s,
                    );
                    let radial = result.pos.length() - t.pos.length();
                    let bounded = radial <= asset.contact.stufe_m + 1e-6
                        && radial
                            >= -world.contact.profile().strata.fahrwerk.absinken_m_pro_s * tick.dt
                                - 1e-6;
                    if bounded
                        && finite_pose(result.pos, result.forward)
                        && self.clear_pose(Some(t.id), result.pos, asset, rules, world)
                    {
                        let out = self.all.get_mut(&id).unwrap();
                        out.last_pos = out.pos;
                        out.pos = result.pos;
                        out.forward = result.forward;
                        out.speed = out.pos.distance(out.last_pos) / tick.dt;
                    }
                }
                continue;
            };
            let result = world
                .fleet
                .all
                .get(&c.tractor)
                .ok_or(TrailerError::Missing)
                .and_then(|v| self.follow_pose(&t, c, v, tick, rules, world));
            let out = self.all.get_mut(&id).unwrap();
            out.last_pos = out.pos;
            match result {
                Ok((pos, f)) => {
                    out.speed = pos.distance(out.pos) / tick.dt;
                    out.pos = pos;
                    out.forward = f;
                }
                Err(e) => {
                    out.coupled = None;
                    out.speed = 0.;
                    broken.push((id, e));
                }
            }
        }
        let all = &self.all;
        let asset = world.assets.get();
        self.transfers.retain(|view| {
            let Some(t) = all.get(&view.trailer) else {
                return false;
            };
            if t.speed > rules.service_speed_m_s || broken.iter().any(|(id, _)| *id == view.trailer)
            {
                return false;
            }
            // No hose or flow witness survives a moved/unsupported endpoint.
            let Some(a) = asset else {
                return false;
            };
            if world_point(world.contact, &a.contact, t.pos, t.forward, a.service_local)
                .is_none_or(|p| p.distance(view.trailer_port) > 1e-5)
            {
                return false;
            }
            match view.peer {
                TransferPeer::Network { tap, source, .. } => {
                    world.gas.source(world.buildings, tap) == Some(source)
                }
                TransferPeer::Vehicle {
                    target,
                    authored_connector,
                } => world.fleet.all.get(&target).is_some_and(|v| {
                    stationary(v, rules)
                        && world
                            .ports
                            .service_port(v, world.contact)
                            .is_some_and(|p| p.distance(authored_connector) <= 1e-5)
                }),
            }
        });
        broken
    }
    fn follow_pose(
        &self,
        t: &Trailer,
        c: Coupling,
        v: &Vehicle,
        tick: TrailerTick,
        rules: &TrailerRules,
        world: &TrailerWorld<'_, '_>,
    ) -> Result<(DVec3, DVec3), TrailerError> {
        let asset = world.assets.get().ok_or(TrailerError::AssetUnavailable)?;
        if c.tractor != v.id
            || !v.last_pos.is_finite()
            || v.last_pos.length() <= 0.
            || c.epoch != tick.epoch
            || !current_driver(world, c.player, v)
            || v.flying
            || v.intent.fly
            || !finite_pose(v.pos, v.forward)
        {
            return Err(TrailerError::Unauthorized);
        }
        let anchor = world
            .ports
            .rear_hitch(v, world.contact)
            .ok_or(TrailerError::NoPort)?;
        let hitch = world_point(
            world.contact,
            &asset.contact,
            t.pos,
            t.forward,
            asset.hitch_local,
        )
        .ok_or(TrailerError::UnsafeGround)?;
        if !anchor.is_finite() || anchor.distance(hitch) > rules.link_limit_m {
            return Err(TrailerError::OutOfReach);
        }
        let load = (t.stock.value() / rules.capacity_l).clamp(0., 1.);
        let max_move = rules.follow_m_s * (1. - load * (1. - rules.loaded_speed_factor)) * tick.dt;
        let n = t.pos.normalize();
        let delta = anchor - hitch;
        let horizontal = delta - n * delta.dot(n);
        let toward = tangent(anchor - t.pos, n);
        let yaw = t.forward.cross(toward).dot(n).atan2(t.forward.dot(toward));
        let turn_limit =
            rules.turn_rad_s * (1. - load * (1. - rules.loaded_speed_factor)) * tick.dt;
        let turn = yaw.clamp(-turn_limit, turn_limit);
        let headed = tangent(t.forward * turn.cos() + n.cross(t.forward) * turn.sin(), n);
        // Translation is bounded separately from the heading. Re-evaluate the
        // actual imported hitch after rotation; never snap to a guessed point.
        let step = horizontal.clamp_length_max(max_move);
        let desired = t.pos + step;
        let result = traverse_ground(
            world.contact,
            &asset.contact,
            t.pos,
            t.forward,
            desired,
            headed,
            tick.dt,
            world.contact.profile().strata.fahrwerk.absinken_m_pro_s,
        );
        if !result.supported
            || result.blocked.is_some()
            || result.fraction < 1. - 1e-6
            || result.pos.distance(t.pos) > max_move + asset.contact.stufe_m + 1e-5
            || !finite_pose(result.pos, result.forward)
        {
            return Err(TrailerError::UnsafeGround);
        }
        // Swept volume against scene occupants, not destination-only overlap.
        let segments = (result.pos.distance(t.pos).max(v.pos.distance(v.last_pos))
            / asset.body_radius_m.min(0.25))
        .ceil()
        .max(4.) as usize;
        if segments > 512 {
            return Err(TrailerError::UnsafeGround);
        }
        for i in 0..=segments {
            let p = t.pos.lerp(result.pos, i as f64 / segments as f64);
            let tractor = v.last_pos.lerp(v.pos, i as f64 / segments as f64);
            if !self.clear_pose_at(Some(t.id), p, asset, rules, world, Some((v.id, tractor))) {
                return Err(TrailerError::Overlap);
            }
        }
        let b = world_point(
            world.contact,
            &asset.contact,
            result.pos,
            result.forward,
            asset.hitch_local,
        )
        .ok_or(TrailerError::UnsafeGround)?;
        if b.distance(anchor) > rules.link_limit_m || !clear_line(world, b, anchor) {
            return Err(TrailerError::UnsafeGround);
        }
        Ok((result.pos, result.forward))
    }
    /// PRE-MOVEMENT gate for the existing E109 accepted tractor proposal. The
    /// host must run this before it commits movement; no post-hoc correction
    /// could repair an overlap caused by an already committed tractor. Unlinked
    /// driving also checks stationary trailers. This does not replace E109.
    pub fn preview_vehicle_move(
        &self,
        role: Role,
        tick: TrailerTick,
        proposal: &Vehicle,
        rules: &TrailerRules,
        world: &TrailerWorld<'_, '_>,
    ) -> Result<(), TrailerError> {
        if role == Role::Guest {
            return Err(TrailerError::Unauthorized);
        }
        if self.epoch != Some(tick.epoch) {
            return Err(TrailerError::OldEpoch);
        }
        if !rules.valid()
            || !finite_positive(tick.dt)
            || tick.dt > 1.
            || self.tick.is_some_and(|t| {
                tick.tick < t.tick || (tick.tick == t.tick && tick.dt.to_bits() != t.dt.to_bits())
            })
        {
            return Err(TrailerError::InvalidTick);
        }
        if self.all.is_empty() {
            return Ok(());
        }
        if !self.contract_matches(rules, world.assets) {
            return Err(TrailerError::InvalidRules);
        }
        let asset = world.assets.get().ok_or(TrailerError::AssetUnavailable)?;
        let current = world
            .fleet
            .all
            .get(&proposal.id)
            .ok_or(TrailerError::Missing)?;
        if current.kind != proposal.kind
            || current.driver != proposal.driver
            || current.pos != proposal.last_pos
            || !finite_pose(proposal.pos, proposal.forward)
        {
            return Err(TrailerError::Unauthorized);
        }
        if let Some(t) = self
            .all
            .values()
            .find(|t| t.coupled.is_some_and(|c| c.tractor == proposal.id))
        {
            self.follow_pose(t, t.coupled.unwrap(), proposal, tick, rules, world)?;
        }
        let r = world.contact.grid.radius();
        let steps = (proposal.pos.distance(proposal.last_pos) / 0.25)
            .ceil()
            .max(4.) as usize;
        if steps > 512 {
            return Err(TrailerError::UnsafeGround);
        }
        if !proposal.flying {
            for i in 0..=steps {
                let p = proposal
                    .last_pos
                    .lerp(proposal.pos, i as f64 / steps as f64);
                if self.all.values().any(|t| {
                    !t.coupled.is_some_and(|c| c.tractor == proposal.id)
                        && body_overlap(
                            p,
                            proposal.kind.hull_radius_m() + rules.clearance_m,
                            t.pos,
                            asset.body_radius_m,
                            r,
                        )
                }) {
                    return Err(TrailerError::Overlap);
                }
            }
        }
        Ok(())
    }
    pub fn views<'a>(
        &'a self,
        assets: &'a TrailerAssets,
        rules: &'a TrailerRules,
        contact: &'a VolumeContact<'a>,
    ) -> impl Iterator<Item = TrailerView> + 'a {
        self.all.values().filter_map(move |t| {
            let a = assets.get()?;
            if !self.contract_matches(rules, assets) || !t.stock.valid(rules.capacity_l) {
                return None;
            }
            Some(TrailerView {
                id: t.id,
                pos: t.pos,
                forward: t.forward,
                stock_l: t.stock.value(),
                fill_fraction: (t.stock.value() / rules.capacity_l).clamp(0., 1.),
                coupling: t.coupled,
                speed: t.speed,
                hitch: world_point(contact, &a.contact, t.pos, t.forward, a.hitch_local)?,
                service: world_point(contact, &a.contact, t.pos, t.forward, a.service_local)?,
            })
        })
    }
    /// No tick orders, delivery budgets or transient links in persistence.
    pub fn snapshot(
        &self,
        assets: &TrailerAssets,
        rules: &TrailerRules,
    ) -> Option<TrailerSnapshot> {
        let a = assets.get()?;
        if !self.contract_matches(rules, assets)
            || self
                .all
                .values()
                .any(|t| !finite_pose(t.pos, t.forward) || !t.stock.valid(rules.capacity_l))
        {
            return None;
        }
        Some(TrailerSnapshot {
            asset_key: a.asset_key.clone(),
            lod_sha256: a.lod_sha256,
            rules: rules.clone(),
            next: self.next,
            items: self
                .all
                .values()
                .map(|t| TrailerRecord {
                    id: t.id,
                    pos: t.pos,
                    forward: t.forward,
                    stock: t.stock,
                })
                .collect(),
        })
    }
    /// Actual persistence preflight. If a freshly excavated support is still
    /// settling, the caller defers the save instead of serializing an invalid
    /// pose or dropping virtual gas. This check is entirely non-mutating.
    pub fn prepare_snapshot(
        &self,
        role: Role,
        rules: &TrailerRules,
        world: &TrailerWorld<'_, '_>,
    ) -> Result<TrailerSnapshot, TrailerError> {
        if role == Role::Guest {
            return Err(TrailerError::Unauthorized);
        }
        let snapshot = self
            .snapshot(world.assets, rules)
            .ok_or(TrailerError::InvalidSnapshot)?;
        let asset = world.assets.get().ok_or(TrailerError::AssetUnavailable)?;
        for t in self.all.values() {
            if parking_pose(world.contact, &asset.contact, t.pos, t.forward)
                .is_none_or(|p| p.distance(t.pos) > 1e-5)
                || !self.clear_pose(Some(t.id), t.pos, asset, rules, world)
            {
                return Err(TrailerError::UnsafeGround);
            }
        }
        Ok(snapshot)
    }
    pub fn restore(
        role: Role,
        epoch: u64,
        snapshot: &TrailerSnapshot,
        rules: &TrailerRules,
        world: &TrailerWorld<'_, '_>,
    ) -> Result<Self, TrailerError> {
        if role == Role::Guest {
            return Err(TrailerError::Unauthorized);
        }
        let a = world.assets.get().ok_or(TrailerError::AssetUnavailable)?;
        if !rules.valid()
            || &snapshot.rules != rules
            || snapshot.asset_key != a.asset_key
            || snapshot.lod_sha256 != a.lod_sha256
            || snapshot.items.len() > rules.max_trailers as usize
        {
            return Err(TrailerError::InvalidSnapshot);
        }
        let mut out = Self {
            next: snapshot.next,
            frozen: Some(FrozenContract {
                asset: a.clone(),
                rules: rules.clone(),
            }),
            ..Default::default()
        };
        out.begin_epoch(role, epoch);
        for r in &snapshot.items {
            if r.id.0 >= out.next
                || out.all.contains_key(&r.id)
                || !finite_pose(r.pos, r.forward)
                || !r.stock.valid(rules.capacity_l)
                || parking_pose(world.contact, &a.contact, r.pos, r.forward)
                    .is_none_or(|p| p.distance(r.pos) > 1e-5)
                || !out.clear_pose(None, r.pos, a, rules, world)
            {
                return Err(TrailerError::InvalidSnapshot);
            }
            out.all.insert(
                r.id,
                Trailer {
                    id: r.id,
                    pos: r.pos,
                    forward: r.forward,
                    stock: r.stock,
                    last_pos: r.pos,
                    speed: 0.,
                    coupled: None,
                    used: Stock::default(),
                },
            );
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::{GeneratorVersion, ToolFamily, WorldSeed},
        planet::{excavation::VolumeHit, grid::PlanetGrid, volume_round::VolumeRound},
        tools::{thermal::ThermalHit, use_tool::travel},
        vehicles::{
            fleet::{
                VehicleKind,
                vehicle_supply_tests::{gas_at, vehicle},
            },
            terrain_contact::{traverse_vehicle_ground, vehicle_parking_pose},
        },
    };
    // These are explicitly test-only geometry/port metadata. No actual
    // trailer GLBs exist in the checked source tree.
    struct TestPorts;
    impl TrailerPorts for TestPorts {
        fn rear_hitch(&self, v: &Vehicle, c: &VolumeContact<'_>) -> Option<DVec3> {
            world_point(
                c,
                c.profile().strata.fahrwerk.vehicle(v.kind),
                v.pos,
                v.forward,
                DVec3::new(0., 0.9, -3.),
            )
        }
        fn service_port(&self, v: &Vehicle, c: &VolumeContact<'_>) -> Option<DVec3> {
            world_point(
                c,
                c.profile().strata.fahrwerk.vehicle(v.kind),
                v.pos,
                v.forward,
                DVec3::new(0., 1.4, 0.),
            )
        }
    }
    const TRAILER: TrailerId = TrailerId(0);
    const TRACTOR: VehicleId = VehicleId(1);
    const TARGET: VehicleId = VehicleId(2);
    fn rules() -> TrailerRules {
        TrailerRules {
            price: 20.,
            capacity_l: 8.,
            transfer_l_s: 10.,
            reach_m: 15.,
            attach_m: 1.,
            link_limit_m: 2.,
            follow_m_s: 3.,
            loaded_speed_factor: 0.6,
            turn_rad_s: 2.,
            service_speed_m_s: 0.2,
            service_radius_m: 12.,
            clearance_m: 0.1,
            max_trailers: 3,
        }
    }
    fn tick(i: u64) -> TrailerTick {
        TrailerTick {
            epoch: 7,
            tick: i,
            dt: 1.,
        }
    }
    fn request(
        f: &mut TrailerFleet,
        actor: PlayerId,
        seq: u32,
        time: u64,
        action: TrailerAction,
        r: &TrailerRules,
        w: &mut TrailerWorld<'_, '_>,
    ) -> TrailerReceipt {
        let peer = TrailerPeer {
            player: actor,
            epoch: 7,
            generation: f.peers.get(&actor).unwrap().generation,
        };
        f.request(
            Role::Host,
            peer,
            OrderId { player: actor, seq },
            tick(time),
            action,
            r,
            w,
        )
    }
    fn fixture() -> (
        Balancing,
        PlanetGrid,
        HomeBase,
        VolumeRound,
        Fleet,
        Players,
        DVec3,
        DVec3,
        DVec3,
        TrailerAssets,
    ) {
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut cfg = strata.unwrap();
        cfg.generator_version = GeneratorVersion::DEPOSITION;
        cfg.relief.start_korridor_radius_m = 100.;
        let profile = cfg.freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let d = travel(home.anchor, home.forward, 41., grid.radius());
        let f = tangent(home.forward, d);
        // Actual E97 excavation well clear of the normal supported route;
        // the adjacent proposal into this real altered region is checked.
        let relief = &volume.profile.strata.relief;
        let cutoff = relief.start_korridor_radius_m + relief.start_uebergang_m + 8.;
        let coast = relief.kueste_hoehe_m;
        // The supported starter is deliberately shallow (60 mm), so choose
        // a real natural dry column outside its transition for the negative.
        let trench = grid
            .ids()
            .map(|id| grid.center(id))
            .find(|dir| {
                dir.distance(home.anchor) * grid.radius() > cutoff
                    && volume.sample(&grid, *dir).is_ok_and(|s| {
                        s.remaining_m >= 1.6
                            && s.remaining_m <= 5.0
                            && s.normal.dot(*dir) > 0.98
                            && s.ground_radius_m > grid.radius() + coast + 0.5
                    })
            })
            .expect("actual natural dry deep column outside starter");
        assert!(volume.sample(&grid, trench).unwrap().remaining_m >= 1.6);
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 8_000_000_000,
        };
        let mut wallet = Ledger::default();
        let (_, receipt) = volume
            .process(
                &grid,
                &values,
                &mut wallet,
                &[VolumeHit {
                    thermal,
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::HOST),
                        shape: HitShape::Disc {
                            center: trench,
                            radius_m: 2.8,
                        },
                        max_area_m2: None,
                        thermal: Some(thermal),
                    },
                }],
            )
            .unwrap();
        assert!(receipt.is_some());
        assert_eq!(volume.sample(&grid, trench).unwrap().remaining_m, 0.);
        let c = VolumeContact {
            grid: &grid,
            volume: &volume,
        };
        let spec = c
            .profile()
            .strata
            .fahrwerk
            .vehicle(VehicleKind::GKlasse)
            .clone();
        let assets = TrailerAssets::from_verified_import(AuthoredTrailer {
            asset_key: "TEST_ONLY_NO_ART".into(),
            lod_paths: [
                "models/TEST_ONLY_L0.glb".into(),
                "models/TEST_ONLY_L1.glb".into(),
                "models/TEST_ONLY_L2.glb".into(),
            ],
            lod_sha256: [[1; 32], [2; 32], [3; 32]],
            body_radius_m: spec.half_extent().max(2.5),
            contact: spec,
            hitch_local: DVec3::new(0., 0.9, 3.),
            service_local: DVec3::new(0., 1.5, 0.),
        })
        .unwrap();
        let a = travel(d, f, 6.1, grid.radius());
        let lateral = f.cross(d).normalize();
        let b = travel(d, lateral, 9., grid.radius());
        let make = |id, dir, kind, player| {
            let forward = tangent(f, dir);
            let pos = vehicle_parking_pose(&c, kind, dir, forward).expect("actual E109 support");
            let mut v = vehicle(kind, pos);
            v.id = id;
            v.forward = forward;
            v.driver = Some(Driver::Player(player));
            v
        };
        let tractor = make(TRACTOR, a, VehicleKind::GKlasse, PlayerId::HOST);
        let target = make(TARGET, b, VehicleKind::Unimog, PlayerId::GUEST);
        let mut players = Players::default();
        let mut fleet = Fleet::default();
        for (actor, v) in [(PlayerId::HOST, tractor), (PlayerId::GUEST, target)] {
            players.join(
                actor,
                PlayerPose {
                    pos: v.pos,
                    look: v.forward,
                },
            );
            players.get_mut(actor).unwrap().vehicle = Some(v.id);
            fleet.all.insert(v.id, v);
        }
        fleet.next = 3;
        (
            values, grid, home, volume, fleet, players, d, f, trench, assets,
        )
    }

    #[test]
    fn e136_no_production_art_or_guessed_ports_and_relative_paths_fail_closed() {
        assert_eq!(
            availability(),
            TrailerAvailability::NoReviewedTrailerAndPorts
        );
        assert!(TrailerAssets::default().get().is_none());
        for path in [
            "../trailer.glb",
            "models/../a.glb",
            "models/a/../../x.glb",
            "models//a.glb",
            "models/C:/a.glb",
            "models/a\\b.glb",
        ] {
            assert!(!valid_asset_path(path), "{path}");
        }
        assert!(valid_asset_path("models/e226/gas_trailer_lod0.glb"));
        assert!(valid_asset_key("gas_trailer"));
        assert!(!valid_asset_key("gas/trailer"));
    }
    #[test]
    fn e136_actual_shared_gas_budget_and_atomic_wallet_stock_rejoin() {
        let (values, grid, home, volume, mut vehicles, players, d, f, _trench, assets) = fixture();
        let c = VolumeContact {
            grid: &grid,
            volume: &volume,
        };
        let gas_dir = travel(d, -f, 10., grid.radius());
        let gas_pos = gas_dir * volume.sample(&grid, gas_dir).unwrap().outer_radius_m;
        let (mut gas, buildings) = gas_at(gas_pos);
        let mut ledger = Ledger::default();
        ledger.money = 100.;
        let r = rules();
        let missing = TrailerAssets::default();
        let mut w = TrailerWorld {
            contact: &c,
            home: &home,
            values: &values,
            players: &players,
            fleet: &mut vehicles,
            buildings: &buildings,
            gas: &mut gas,
            ledger: &mut ledger,
            research: None,
            powertrain: None,
            assets: &missing,
            ports: &TestPorts,
        };
        let mut trailers = TrailerFleet::default();
        assert!(trailers.begin_epoch(Role::Host, 7));
        let host_peer = trailers.admit_peer(Role::Host, PlayerId::HOST, 1).unwrap();
        trailers.admit_peer(Role::Host, PlayerId::GUEST, 1).unwrap();
        let purchase = TrailerAction::Purchase {
            direction: d,
            forward: f,
        };
        let forged = trailers.request(
            Role::Guest,
            host_peer,
            OrderId {
                player: PlayerId::HOST,
                seq: 1,
            },
            tick(1),
            purchase,
            &r,
            &mut w,
        );
        assert_eq!(
            forged.outcome,
            TrailerOutcome::Rejected(TrailerError::Unauthorized)
        );
        let unavailable = request(&mut trailers, PlayerId::HOST, 1, 1, purchase, &r, &mut w);
        assert_eq!(
            unavailable.outcome,
            TrailerOutcome::Rejected(TrailerError::AssetUnavailable)
        );
        assert_eq!(w.ledger.money, 100.);
        w.assets = &assets;
        let bought = request(&mut trailers, PlayerId::HOST, 2, 1, purchase, &r, &mut w);
        assert_eq!(bought.outcome, TrailerOutcome::Purchased(TRAILER));
        let duplicate = request(&mut trailers, PlayerId::HOST, 2, 1, purchase, &r, &mut w);
        assert!(duplicate.replayed);
        assert_eq!(w.ledger.money, 80.);
        let old = request(&mut trailers, PlayerId::HOST, 1, 1, purchase, &r, &mut w);
        assert_eq!(
            old.outcome,
            TrailerOutcome::Rejected(TrailerError::StaleOrder)
        );
        let couple = TrailerAction::Couple {
            trailer: TRAILER,
            tractor: TRACTOR,
        };
        assert_eq!(
            request(&mut trailers, PlayerId::HOST, 3, 1, couple, &r, &mut w).outcome,
            TrailerOutcome::Coupled(TRAILER)
        );
        let rate = values.versorgung.gas_l_pro_s;
        let direct = w
            .gas
            .request_at(w.buildings, w.values, gas_pos, rate * 0.25, 1., true);
        assert_eq!(direct, rate * 0.25);
        let fill = TrailerAction::Fill {
            trailer: TRAILER,
            wanted_l: 100.,
        };
        let got = request(&mut trailers, PlayerId::HOST, 4, 1, fill, &r, &mut w);
        let TrailerOutcome::Filled { delivered_l, .. } = got.outcome else {
            panic!("actual source: {got:?}")
        };
        assert_eq!(delivered_l + direct, rate);
        let actual_fill = *trailers.confirmed_transfers().next().unwrap();
        assert_eq!(actual_fill.actual_l, delivered_l);
        assert!(
            matches!(actual_fill.peer,TransferPeer::Network{source:BuildingId(1),tap:BuildingId(1),network_position,authored_connector:None} if network_position==gas_pos)
        );
        assert!(
            actual_fill.hose_endpoints().is_none(),
            "no real named network port fixture; no guessed hose"
        );
        assert_eq!(
            w.gas
                .request_at(w.buildings, w.values, gas_pos, rate, 1., true),
            0.
        );
        let supply = TrailerAction::Supply {
            trailer: TRAILER,
            target: TARGET,
            wanted_l: 1.0,
        };
        let received = request(&mut trailers, PlayerId::GUEST, 1, 1, supply, &r, &mut w);
        let TrailerOutcome::Supplied {
            delivered_l: amount,
            rounding_l,
            ..
        } = received.outcome
        else {
            panic!("actual sink: {received:?}")
        };
        assert_eq!(amount, 1.);
        assert_eq!(rounding_l, 0.);
        assert_eq!(w.fleet.all[&TARGET].energy, 1.);
        assert_eq!(trailers.all[&TRAILER].stock.value(), delivered_l - 1.);
        assert_eq!(trailers.confirmed_transfers().count(), 2);
        let actual_sink = *trailers.confirmed_transfers().last().unwrap();
        assert!(matches!(
            actual_sink.peer,
            TransferPeer::Vehicle { target: TARGET, .. }
        ));
        assert!(
            actual_sink.hose_endpoints().is_some(),
            "only fixture-authored actual endpoints"
        );
        assert!(request(&mut trailers, PlayerId::GUEST, 1, 1, supply, &r, &mut w).replayed);
        assert_eq!(
            trailers.confirmed_transfers().count(),
            2,
            "duplicate never adds a second hose receipt"
        );
        assert_eq!(w.fleet.all[&TARGET].energy, 1.);
        // Reverse duplicate and a second mobile fill cannot reset source flow.
        assert_eq!(
            request(&mut trailers, PlayerId::HOST, 5, 1, fill, &r, &mut w).outcome,
            TrailerOutcome::Rejected(TrailerError::NoSupply)
        );
        assert_eq!(
            request(
                &mut trailers,
                PlayerId::HOST,
                6,
                1,
                TrailerAction::Uncouple { trailer: TRAILER },
                &r,
                &mut w
            )
            .outcome,
            TrailerOutcome::Released(TRAILER)
        );
        assert_eq!(
            trailers.confirmed_transfers().count(),
            0,
            "uncouple removes live service view"
        );
        let snap = trailers.prepare_snapshot(Role::Host, &r, &w).unwrap();
        let bytes = postcard::to_stdvec(&snap).unwrap();
        let reloaded: TrailerSnapshot = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(snap, reloaded);
        let restored = TrailerFleet::restore(Role::Host, 8, &reloaded, &r, &w).unwrap();
        assert_eq!(restored.snapshot(&assets, &r), Some(snap));
        assert!(restored.all[&TRAILER].coupled.is_none());
        assert_eq!(restored.all[&TRAILER].stock.value(), delivered_l - 1.);
        assert_eq!(w.ledger.money, 80.);
        assert_eq!(restored.confirmed_transfers().count(), 0);

        // The same guest connection number cannot request another liter,
        // even after an apparent reconnect. An explicitly newer actual
        // connection generation is the only way to reuse guest order 1.
        let old_peer = TrailerPeer {
            player: PlayerId::GUEST,
            epoch: 7,
            generation: 1,
        };
        let before = trailers.all[&TRAILER].stock.value();
        trailers.disconnect(Role::Host, PlayerId::GUEST);
        assert!(trailers.admit_peer(Role::Host, PlayerId::GUEST, 1).is_err());
        let small = TrailerAction::Supply {
            trailer: TRAILER,
            target: TARGET,
            wanted_l: 0.20,
        };
        let old_after_loss = trailers.request(
            Role::Host,
            old_peer,
            OrderId {
                player: PlayerId::GUEST,
                seq: 99,
            },
            tick(2),
            small,
            &r,
            &mut w,
        );
        assert_eq!(
            old_after_loss.outcome,
            TrailerOutcome::Rejected(TrailerError::Unauthorized)
        );
        assert_eq!(trailers.all[&TRAILER].stock.value(), before);
        // Existing real session clears the guest ordinary order ledger on
        // auth before calling this adapter; the adapter never does so itself.
        w.ledger.forget_orders(PlayerId::GUEST);
        let fresh = trailers.admit_peer(Role::Host, PlayerId::GUEST, 2).unwrap();
        let id = OrderId {
            player: PlayerId::GUEST,
            seq: 1,
        };
        let result = trailers.request(Role::Host, fresh, id, tick(2), small, &r, &mut w);
        let TrailerOutcome::Supplied {
            delivered_l,
            rounding_l,
            ..
        } = result.outcome
        else {
            panic!("new actual peer must operate: {result:?}")
        };
        assert!(delivered_l + rounding_l > 0. && delivered_l + rounding_l <= 0.20);
        let after = trailers.all[&TRAILER].stock.value();
        assert!(after < before && after >= 0.);
        assert!(
            trailers
                .request(Role::Host, fresh, id, tick(2), small, &r, &mut w)
                .replayed
        );
        assert_eq!(
            trailers
                .request(Role::Host, fresh, id, tick(2), fill, &r, &mut w)
                .outcome,
            TrailerOutcome::Rejected(TrailerError::Duplicate)
        );
        assert_eq!(trailers.all[&TRAILER].stock.value(), after);
        assert_eq!(trailers.confirmed_transfers().count(), 1);
        let mut wrong = r.clone();
        wrong.capacity_l += 1.;
        assert_eq!(
            request(&mut trailers, PlayerId::HOST, 7, 3, fill, &wrong, &mut w).outcome,
            TrailerOutcome::Rejected(TrailerError::InvalidRules)
        );
        assert_eq!(trailers.all[&TRAILER].stock.value(), after);
        assert_eq!(w.ledger.money, 80.);
        assert_eq!(trailers.snapshot(&assets, &wrong), None);
        assert!(trailers.prepare_snapshot(Role::Host, &r, &w).is_ok());

        // Exercise the real typed E132 paid virtual capacity path. Preload
        // the fixture with its old full tank and enough fixture funds, then
        // use the ordinary authoritative E132 purchase (no fake part values).
        use crate::vehicles::powertrain_parts::{
            GarageReadiness, MachineFactors, Part, PurchaseRequest, Status, Target,
        };
        let campaign = Balancing::load_campaign_bundle(crate::balancing::PATH).unwrap();
        let mut powertrain =
            PowertrainState::from_frozen(campaign.require_campaign().unwrap()).unwrap();
        let full_old = w.fleet.all[&TARGET].capacity(w.values);
        {
            let v = w.fleet.all.get_mut(&TARGET).unwrap();
            v.driver = None;
            v.energy = full_old;
        }
        w.ledger.money = 1000.;
        let actual = powertrain.purchase(
            PurchaseRequest {
                order: OrderId {
                    player: PlayerId::HOST,
                    seq: 8,
                },
                target: Target {
                    vehicle: TARGET,
                    part: Part::Tank,
                    rank: 1,
                },
            },
            Role::Host,
            w.players,
            GarageReadiness::Ready { vehicle: TARGET },
            w.fleet,
            w.ledger,
            w.values,
            MachineFactors::default(),
        );
        assert_eq!(actual.status, Status::Purchased);
        assert_eq!(
            w.fleet.all[&TARGET].energy, full_old,
            "paid upgrade cannot itself fill the virtual tank"
        );
        assert!(
            w.fleet.all[&TARGET]
                .capacity_upgraded(w.values, None, Some(&powertrain))
                .unwrap()
                > full_old
        );
        w.powertrain = Some(&powertrain);
        let stock = trailers.all[&TRAILER].stock.value();
        let extra = TrailerAction::Supply {
            trailer: TRAILER,
            target: TARGET,
            wanted_l: 0.15,
        };
        let delivered = request(&mut trailers, PlayerId::HOST, 9, 3, extra, &r, &mut w);
        assert!(
            matches!(delivered.outcome,TrailerOutcome::Supplied{delivered_l,..} if delivered_l>0.)
        );
        assert!(w.fleet.all[&TARGET].energy > full_old);
        assert!(trailers.all[&TRAILER].stock.value() < stock);
    }
    #[test]
    fn e136_real_e97_trailer_sweep_and_preflight_do_not_move_or_debit_on_rejection() {
        let (values, grid, home, volume, mut vehicles, players, d, f, trench, assets) = fixture();
        let c = VolumeContact {
            grid: &grid,
            volume: &volume,
        };
        let mut gas = GasNetwork::default();
        let buildings = Buildings::default();
        let mut ledger = Ledger::default();
        ledger.money = 100.;
        let r = rules();
        let mut w = TrailerWorld {
            contact: &c,
            home: &home,
            values: &values,
            players: &players,
            fleet: &mut vehicles,
            buildings: &buildings,
            gas: &mut gas,
            ledger: &mut ledger,
            research: None,
            powertrain: None,
            assets: &assets,
            ports: &TestPorts,
        };
        let mut trailers = TrailerFleet::default();
        trailers.begin_epoch(Role::Host, 7);
        trailers.admit_peer(Role::Host, PlayerId::HOST, 1).unwrap();
        trailers.admit_peer(Role::Host, PlayerId::GUEST, 1).unwrap();
        let p = request(
            &mut trailers,
            PlayerId::HOST,
            1,
            1,
            TrailerAction::Purchase {
                direction: d,
                forward: f,
            },
            &r,
            &mut w,
        );
        assert_eq!(p.outcome, TrailerOutcome::Purchased(TRAILER));
        let a = request(
            &mut trailers,
            PlayerId::HOST,
            2,
            1,
            TrailerAction::Couple {
                trailer: TRAILER,
                tractor: TRACTOR,
            },
            &r,
            &mut w,
        );
        assert_eq!(a.outcome, TrailerOutcome::Coupled(TRAILER));
        let asset = assets.get().unwrap();
        let along = tangent(f, trench);
        let across = trench.cross(along).normalize();
        let planet_radius = grid.radius();
        let rim = (0..8)
            .flat_map(|sector| {
                let a = sector as f64 * std::f64::consts::TAU / 8.;
                let h = along * a.cos() + across * a.sin();
                (0..41).map(move |i| travel(trench, h, 1.0 + i as f64 * 0.075, planet_radius))
            })
            .find(|&dir| parking_pose(&c, &asset.contact, dir, tangent(f, dir)).is_none())
            .expect("actual E97 altered rim contains a nontraversable support");
        let bad = request(
            &mut trailers,
            PlayerId::HOST,
            3,
            1,
            TrailerAction::Purchase {
                direction: rim,
                forward: tangent(f, rim),
            },
            &r,
            &mut w,
        );
        assert_eq!(
            bad.outcome,
            TrailerOutcome::Rejected(TrailerError::UnsafeGround)
        );
        assert_eq!(w.ledger.money, 80.);
        let previous = trailers.all[&TRAILER].clone();
        let old = w.fleet.all[&TRACTOR].clone();
        let mut candidate = old.clone();
        let dir = travel(old.pos.normalize(), old.forward, 0.45, grid.radius());
        let step = traverse_vehicle_ground(
            &c,
            c.profile().strata.fahrwerk.vehicle(old.kind),
            old.kind,
            0.,
            old.pos,
            old.forward,
            dir * old.pos.length(),
            tangent(old.forward, dir),
            1.,
            c.profile().strata.fahrwerk.absinken_m_pro_s,
        );
        assert!(step.supported && step.blocked.is_none());
        candidate.last_pos = old.pos;
        candidate.pos = step.pos;
        candidate.forward = step.forward;
        trailers
            .preview_vehicle_move(Role::Host, tick(2), &candidate, &r, &w)
            .unwrap();
        // Pure preflight never moves either object.
        assert_eq!(w.fleet.all[&TRACTOR], old);
        assert_eq!(trailers.all[&TRAILER].pos, previous.pos);
        w.fleet.all.insert(TRACTOR, candidate.clone());
        assert!(trailers.advance(Role::Host, tick(2), &r, &w).is_empty());
        let after = trailers.all[&TRAILER].clone();
        assert!(
            after.pos.distance(previous.pos) > 0.1
                && after.pos.distance(previous.pos) <= r.follow_m_s
        );
        assert!(trailers.advance(Role::Host, tick(2), &r, &w).is_empty());
        assert_eq!(trailers.all[&TRAILER].pos, after.pos);
        assert_eq!(after.stock, previous.stock);
        // A proposal to reverse exactly onto the trailer is refused before
        // committing any tractor movement (not repaired by a teleport).
        let mut overlap = candidate.clone();
        overlap.last_pos = candidate.pos;
        overlap.pos = vehicle_parking_pose(&c, overlap.kind, after.pos, after.forward).unwrap();
        overlap.forward = after.forward;
        assert!(
            trailers
                .preview_vehicle_move(Role::Host, tick(3), &overlap, &r, &w)
                .is_err()
        );
        assert_eq!(w.fleet.all[&TRACTOR], candidate);
        assert_eq!(trailers.all[&TRAILER].pos, after.pos);
        let mut flight = candidate;
        flight.intent.fly = true;
        w.fleet.all.insert(TRACTOR, flight);
        assert_eq!(
            trailers.advance(Role::Host, tick(3), &r, &w),
            vec![(TRAILER, TrailerError::Unauthorized)]
        );
        assert!(trailers.all[&TRAILER].coupled.is_none());
        assert_eq!(trailers.all[&TRAILER].stock, after.stock);
        assert_eq!(w.ledger.money, 80.);
    }
    #[test]
    fn e136_compensated_stock_does_not_create_rounded_away_units() {
        let mut s = Stock::default();
        s.add(7.);
        s.add(1e-16);
        let expected = s;
        assert!(s.valid(8.));
        assert_eq!(s.available(), 7.);
        s.add(-7.);
        assert!(s.available() > 0. && s.available() <= 1e-16);
        s.add(7.);
        assert_eq!(s, expected);
        let mut near = Stock { hi: 8., lo: 0. };
        near.add(-1e-16);
        assert!(near.valid(8.));
        assert!(near.available() < 8.);
        assert!(near.remaining(8.) > 0.);
    }
}
