//! E205 host-owned second seat. Fleet.driver remains the ONLY control owner;
//! PlayerState.vehicle remains the existing bidirectional location link.
//! No mirrored/inferred seat and no passenger in a fallback model. The shipped
//! Claude GLBs lack a distinct passenger pelvis/camera, so live capability
//! starts empty until the exact all-LOD imported-art contract is approved.
use super::{
    fleet::{Driver, Fleet, Vehicle, VehicleKind, tangent},
    terrain_contact::ContactSurface,
};
use crate::{
    balancing::Balancing,
    game::home_base::HomeBase,
    session::{Players, Role, types::*},
};
use bevy::{math::DVec3, prelude::*, world_serialization::WorldAsset};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const PASSENGER_SEAT: &str = "Seat_Passenger";
pub const PASSENGER_CAMERA: &str = "Camera_Passenger";
pub const REPLICA_KEY: &str = "beifahrer";
pub const OFFERS_KEY: &str = "sitzwechsel";
const ANCHOR_TOL_M: f32 = 0.001; // Art validation tolerance, not gameplay tuning.
const STILL_EPS: f64 = 1e-6;

pub fn supported_kind(kind: VehicleKind) -> bool {
    matches!(
        kind,
        VehicleKind::GKlasse | VehicleKind::Unimog | VehicleKind::Cessna
    )
}
pub fn asset_paths(kind: VehicleKind) -> Option<[&'static str; 3]> {
    Some(match kind {
        VehicleKind::GKlasse => [
            "models/e226/gelaendewagen_lod0.glb",
            "models/e226/gelaendewagen_lod1.glb",
            "models/e226/gelaendewagen_lod2.glb",
        ],
        VehicleKind::Unimog => [
            "models/e226/unimog_lod0.glb",
            "models/e226/unimog_lod1.glb",
            "models/e226/unimog_lod2.glb",
        ],
        VehicleKind::Cessna => [
            "models/e226/buschflugzeug_lod0.glb",
            "models/e226/buschflugzeug_lod1.glb",
            "models/e226/buschflugzeug_lod2.glb",
        ],
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatError {
    NotAuthority,
    Identity,
    DuplicateOrder,
    UnknownPlayer,
    NotConnected,
    AlreadySeated,
    UnknownVehicle,
    MissingArt,
    UnsupportedKind,
    Helper,
    Full,
    MovingOrFlying,
    OutOfReach,
    NoSupport,
    NotSeated,
    NoPilot,
    NoPassenger,
    OfferMissing,
    OfferStale,
    OwnOffer,
    CorruptLinks,
    AnchorMissing(&'static str),
    AnchorDuplicate(&'static str),
    AnchorInvalid(&'static str),
    LodMismatch(&'static str),
    ArtNotReviewed,
}
impl SeatError {
    pub fn message(self) -> &'static str {
        match self {
            Self::NotAuthority => "Nur der Host ändert Sitzbelegungen.",
            Self::Identity => "Ungültiger Absender.",
            Self::DuplicateOrder => "Auftrag bereits verarbeitet.",
            Self::UnknownPlayer | Self::NotConnected => "Spieler nicht verbunden.",
            Self::AlreadySeated => "Du sitzt bereits in einem Fahrzeug.",
            Self::UnknownVehicle => "Fahrzeug fehlt.",
            Self::MissingArt | Self::ArtNotReviewed => "Beifahrersitz noch nicht freigegeben.",
            Self::UnsupportedKind => "Kein Beifahrersitz in diesem Fahrzeug.",
            Self::Helper => "Das Fahrzeug wird von einem Helfer gefahren.",
            Self::Full => "Beide Sitze besetzt.",
            Self::MovingOrFlying => "Erst sicher anhalten und landen.",
            Self::OutOfReach => "Zu weit vom Fahrzeug entfernt.",
            Self::NoSupport => "Kein sicherer, trockener Boden am Einstieg/Ausstieg.",
            Self::NotSeated => "Du sitzt in keinem Fahrzeug.",
            Self::NoPilot => "Kein Pilot für Sitzwechsel.",
            Self::NoPassenger => "Kein Beifahrer für Sitzwechsel.",
            Self::OfferMissing | Self::OfferStale => "Sitzwechsel nicht mehr aktuell.",
            Self::OwnOffer => "Partner muss Sitzwechsel bestätigen.",
            Self::CorruptLinks => "Sitzbelegung inkonsistent.",
            Self::AnchorMissing(_)
            | Self::AnchorDuplicate(_)
            | Self::AnchorInvalid(_)
            | Self::LodMismatch(_) => "Modellanker fehlen oder stimmen nicht überein.",
        }
    }
}

#[derive(Clone, Debug)]
struct NamedAnchor {
    relative: Mat4,
    path: Vec<String>,
}
fn get_anchor(scene: &WorldAsset, name: &'static str) -> Result<NamedAnchor, SeatError> {
    let world = &scene.world;
    let mut q = world
        .try_query::<(Entity, &Name)>()
        .ok_or(SeatError::AnchorMissing(name))?;
    let mut exact = q
        .iter(world)
        .filter(|(_, n)| n.as_str() == name)
        .map(|(e, _)| e);
    let mut e = exact.next().ok_or(SeatError::AnchorMissing(name))?;
    if exact.next().is_some() {
        return Err(SeatError::AnchorDuplicate(name));
    }
    let mut path = Vec::new();
    let mut relative = Mat4::IDENTITY;
    let mut seen = BTreeSet::new();
    for _ in 0..32 {
        if !seen.insert(e) {
            return Err(SeatError::AnchorInvalid(name));
        }
        let n = world
            .get::<Name>(e)
            .ok_or(SeatError::AnchorInvalid(name))?
            .as_str();
        path.push(n.to_owned());
        if n == "Ground" {
            path.reverse();
            let a = relative.to_cols_array();
            if !a.iter().all(|v| v.is_finite()) || relative.determinant().abs() < 1e-6 {
                return Err(SeatError::AnchorInvalid(name));
            }
            return Ok(NamedAnchor { relative, path });
        }
        let t = world
            .get::<Transform>(e)
            .ok_or(SeatError::AnchorInvalid(name))?;
        relative = t.to_matrix() * relative;
        e = world
            .get::<ChildOf>(e)
            .ok_or(SeatError::AnchorInvalid(name))?
            .parent();
    }
    Err(SeatError::AnchorInvalid(name))
}
#[derive(Clone, Debug)]
pub struct SeatLayout {
    driver: NamedAnchor,
    passenger: NamedAnchor,
    camera: NamedAnchor,
    driver_camera: NamedAnchor,
}
impl SeatLayout {
    pub fn passenger_transform(&self) -> Mat4 {
        self.passenger.relative
    }
    pub fn camera_transform(&self) -> Mat4 {
        self.camera.relative
    }
    fn import(
        scene: &WorldAsset,
        min_separation_m: f32,
        eye_height_m: f32,
    ) -> Result<Self, SeatError> {
        let a = Self {
            driver: get_anchor(scene, "Seat_Driver")?,
            passenger: get_anchor(scene, PASSENGER_SEAT)?,
            camera: get_anchor(scene, PASSENGER_CAMERA)?,
            driver_camera: get_anchor(scene, "Camera")?,
        };
        let pelvis = a.passenger.relative.transform_point3(Vec3::ZERO);
        let driver = a.driver.relative.transform_point3(Vec3::ZERO);
        let eye = a.camera.relative.transform_point3(Vec3::ZERO);
        let driver_eye = a.driver_camera.relative.transform_point3(Vec3::ZERO);
        // Both children must follow the actual same articulated cab/hull, not
        // a phantom static root or the same exclusive driver/helper anchor.
        let parent = |n: &NamedAnchor| n.path[..n.path.len() - 1].to_vec();
        if !min_separation_m.is_finite()
            || min_separation_m <= 0.
            || !eye_height_m.is_finite()
            || eye_height_m <= 0.
            || parent(&a.driver) != parent(&a.passenger)
            || parent(&a.passenger) != parent(&a.camera)
            || parent(&a.driver) != parent(&a.driver_camera)
            || (pelvis - driver).with_y(0.).length() < min_separation_m
            || eye.y <= pelvis.y
            || eye.distance(pelvis) > eye_height_m + ANCHOR_TOL_M
            || eye.distance(driver_eye) < min_separation_m * 0.5
        {
            return Err(SeatError::AnchorInvalid(PASSENGER_SEAT));
        }
        Ok(a)
    }
    fn agrees(&self, b: &Self) -> Result<(), SeatError> {
        for (name, a, b) in [
            ("Seat_Driver", &self.driver, &b.driver),
            (PASSENGER_SEAT, &self.passenger, &b.passenger),
            (PASSENGER_CAMERA, &self.camera, &b.camera),
            ("Camera", &self.driver_camera, &b.driver_camera),
        ] {
            if a.path != b.path
                || a.relative
                    .to_cols_array()
                    .into_iter()
                    .zip(b.relative.to_cols_array())
                    .any(|(x, y)| (x - y).abs() > ANCHOR_TOL_M)
            {
                return Err(SeatError::LodMismatch(name));
            }
        }
        Ok(())
    }
}
/// Trust boundary: registry supplies genuine host-side imported Scene(0) for
/// the exact three `asset_paths`; model author's real seated art acceptance
/// must be recorded before granting the seat. No client-controlled flag.
#[derive(Resource, Default)]
pub struct SeatLayouts(BTreeMap<&'static str, SeatLayout>);
impl SeatLayouts {
    pub fn get(&self, kind: VehicleKind) -> Option<&SeatLayout> {
        self.0.get(kind.key())
    }
    pub fn revoke(&mut self, kind: VehicleKind) {
        self.0.remove(kind.key());
    }
    pub fn verify_lods(
        &mut self,
        kind: VehicleKind,
        scenes: [&WorldAsset; 3],
        values: &Balancing,
        reviewed: bool,
    ) -> Result<(), SeatError> {
        self.revoke(kind);
        if !supported_kind(kind) {
            return Err(SeatError::UnsupportedKind);
        }
        let separation = (values.homebase.collision_radius_m * 2.) as f32;
        let eye = values.bewegung.augenhoehe_m as f32;
        let lod0 = SeatLayout::import(scenes[0], separation, eye)?;
        for scene in scenes.into_iter().skip(1) {
            lod0.agrees(&SeatLayout::import(scene, separation, eye)?)?;
        }
        if !reviewed {
            return Err(SeatError::ArtNotReviewed);
        }
        self.0.insert(kind.key(), lod0);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeatRole {
    Driver,
    Passenger,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OccupiedSeat {
    pub vehicle: VehicleId,
    pub role: SeatRole,
}
/// Persisted/replicated alongside Fleet and Players, validated as one atomic
/// prepared change. The exclusive pilot/helper remains stored in Fleet.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassengerSeats {
    by_vehicle: BTreeMap<VehicleId, PlayerId>,
}
impl PassengerSeats {
    pub fn passenger(&self, vehicle: VehicleId) -> Option<PlayerId> {
        self.by_vehicle.get(&vehicle).copied()
    }
    pub fn is_empty(&self) -> bool {
        self.by_vehicle.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (VehicleId, PlayerId)> + '_ {
        self.by_vehicle.iter().map(|(v, p)| (*v, *p))
    }
    pub fn seat_of(&self, fleet: &Fleet, players: &Players, id: PlayerId) -> Option<OccupiedSeat> {
        let vehicle = players.get(id)?.vehicle?;
        let v = fleet.all.get(&vehicle)?;
        let role = if v.driver == Some(Driver::Player(id)) {
            SeatRole::Driver
        } else if self.passenger(vehicle) == Some(id) {
            SeatRole::Passenger
        } else {
            return None;
        };
        Some(OccupiedSeat { vehicle, role })
    }
    /// Existing host drive receiver uses this instead of any generic seated flag.
    /// A disconnected reserved pilot, helper, passenger or spoofed ID never
    /// acquires a player's control right; helper control stays its old path.
    pub fn driver_for_controls(
        &self,
        fleet: &Fleet,
        players: &Players,
        v: VehicleId,
    ) -> Option<PlayerId> {
        let Driver::Player(id) = fleet.all.get(&v)?.driver? else {
            return None;
        };
        (players.get(id)?.connected
            && self.seat_of(fleet, players, id)
                == Some(OccupiedSeat {
                    vehicle: v,
                    role: SeatRole::Driver,
                }))
        .then_some(id)
    }
    pub fn validate_links(&self, fleet: &Fleet, players: &Players) -> Result<(), SeatError> {
        let mut occupied = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for player in &players.0 {
            if !ids.insert(player.id) {
                return Err(SeatError::CorruptLinks);
            }
        }
        for (id, v) in &fleet.all {
            if v.id != *id {
                return Err(SeatError::CorruptLinks);
            }
            if let Some(Driver::Player(p)) = v.driver {
                if !occupied.insert(p) || players.get(p).is_none_or(|s| s.vehicle != Some(*id)) {
                    return Err(SeatError::CorruptLinks);
                }
            }
            if let Some(p) = self.passenger(*id) {
                if !supported_kind(v.kind)
                    || v.driver == Some(Driver::Helper)
                    || !occupied.insert(p)
                    || players.get(p).is_none_or(|s| s.vehicle != Some(*id))
                {
                    return Err(SeatError::CorruptLinks);
                }
            }
        }
        if self.by_vehicle.keys().any(|id| !fleet.all.contains_key(id))
            || players
                .0
                .iter()
                .any(|p| p.vehicle.is_some() && !occupied.contains(&p.id))
        {
            return Err(SeatError::CorruptLinks);
        }
        Ok(())
    }
    /// E135 coupling consent fingerprint: BOTH occupied player roles, including
    /// a passenger without a pilot. Keep this exact value until apply; callers
    /// must compare it again after confirmation/rejoin/seat changes. A retained
    /// disconnected seat blocks towing consent, never silently waives it.
    pub fn recovery_voters(
        &self,
        fleet: &Fleet,
        players: &Players,
        vehicle: VehicleId,
    ) -> Result<RecoveryVoters, SeatError> {
        self.validate_links(fleet, players)?;
        let v = fleet.all.get(&vehicle).ok_or(SeatError::UnknownVehicle)?;
        let pilot = match v.driver {
            Some(Driver::Player(id)) => Some(id),
            _ => None,
        };
        let passenger = self.passenger(vehicle);
        if [pilot, passenger]
            .into_iter()
            .flatten()
            .any(|id| players.get(id).is_none_or(|p| !p.connected))
        {
            return Err(SeatError::NotConnected);
        }
        Ok(RecoveryVoters {
            vehicle,
            pilot,
            passenger,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecoveryVoters {
    pub vehicle: VehicleId,
    pub pilot: Option<PlayerId>,
    pub passenger: Option<PlayerId>,
}
impl RecoveryVoters {
    pub fn players(self) -> impl Iterator<Item = PlayerId> {
        [self.pilot, self.passenger].into_iter().flatten()
    }
}

/// The host decodes these from typed ActionKind variants (append-only protocol
/// version change). Sender identity and sequence use the existing authenticated
/// Action.player and Action.seq, never a claimed role from this payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeatCommand {
    Board(VehicleId),
    Exit,
    RequestSwap(VehicleId),
    AcceptSwap { vehicle: VehicleId, offer: OrderId },
    CancelSwap(VehicleId),
    TakeVacantDriver,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatOutcome {
    Boarded(SeatRole),
    Exited,
    OfferPlaced,
    OfferCancelled,
    Swapped,
    TookDriver,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwapOffer {
    pub order: OrderId,
    pub vehicle: VehicleId,
    pub pilot: PlayerId,
    pub passenger: PlayerId,
    pub epoch: u64,
}
/// Replicate offers transiently, not in saves. Host local accepted sequence
/// cursors and peer lifecycle are intentionally NOT serialized in this resource.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatOffers {
    offers: BTreeMap<VehicleId, SwapOffer>,
}
impl SeatOffers {
    pub fn offer(&self, id: VehicleId) -> Option<SwapOffer> {
        self.offers.get(&id).copied()
    }
    pub fn clear(&mut self) {
        self.offers.clear()
    }
}
#[derive(Resource, Default)]
pub struct SeatAuthority {
    epoch: Option<u64>,
    connected: BTreeMap<PlayerId, bool>,
    last_seq: BTreeMap<PlayerId, u32>,
}
impl SeatAuthority {
    /// Call on EVERY authenticated disconnect/rejoin, even if they land in
    /// the same fixed tick. Transport's normal replay filter remains primary.
    pub fn connection_changed(
        &mut self,
        offers: &mut SeatOffers,
        player: PlayerId,
        connected: bool,
    ) {
        self.connected.insert(player, connected);
        self.last_seq.remove(&player);
        offers.clear();
    }
    pub fn refresh(&mut self, offers: &mut SeatOffers, players: &Players, epoch: u64) {
        if self.epoch != Some(epoch) {
            self.epoch = Some(epoch);
            self.connected.clear();
            self.last_seq.clear();
            offers.clear();
        }
        for p in &players.0 {
            if self.connected.get(&p.id) != Some(&p.connected) {
                self.connection_changed(offers, p.id, p.connected);
            }
        }
        let removed: Vec<_> = self
            .connected
            .keys()
            .copied()
            .filter(|id| players.get(*id).is_none())
            .collect();
        for id in removed {
            self.connection_changed(offers, id, false);
            self.connected.remove(&id);
        }
    }
    fn check(
        &mut self,
        role: Role,
        sender: PlayerId,
        order: OrderId,
        players: &Players,
    ) -> Result<(), SeatError> {
        if role == Role::Guest {
            return Err(SeatError::NotAuthority);
        }
        if sender != order.player
            || !matches!(sender, PlayerId::HOST | PlayerId::GUEST)
            || order.seq == 0
        {
            return Err(SeatError::Identity);
        }
        if role == Role::Solo && sender != PlayerId::HOST {
            return Err(SeatError::Identity);
        }
        if !players
            .get(sender)
            .ok_or(SeatError::UnknownPlayer)?
            .connected
        {
            return Err(SeatError::NotConnected);
        }
        if self
            .last_seq
            .get(&sender)
            .is_some_and(|last| order.seq <= *last)
        {
            return Err(SeatError::DuplicateOrder);
        }
        self.last_seq.insert(sender, order.seq);
        Ok(())
    }
    pub fn apply(
        &mut self,
        role: Role,
        sender: PlayerId,
        order: OrderId,
        epoch: u64,
        command: SeatCommand,
        ctx: &mut SeatContext<'_>,
    ) -> Result<SeatOutcome, SeatError> {
        if role == Role::Guest {
            return Err(SeatError::NotAuthority);
        }
        self.refresh(ctx.offers, ctx.players, epoch);
        self.check(role, sender, order, ctx.players)?;
        ctx.seats.validate_links(ctx.fleet, ctx.players)?;
        match command {
            SeatCommand::Board(v) => ctx.board(sender, v),
            SeatCommand::Exit => ctx.exit(sender),
            SeatCommand::TakeVacantDriver => ctx.take_driver(sender),
            SeatCommand::RequestSwap(v) => {
                let (pilot, passenger) = ctx.swap_pair(v, sender)?;
                if ctx.offers.offer(v).is_some() {
                    return Err(SeatError::OfferStale);
                }
                ctx.offers.offers.insert(
                    v,
                    SwapOffer {
                        order,
                        vehicle: v,
                        pilot,
                        passenger,
                        epoch,
                    },
                );
                Ok(SeatOutcome::OfferPlaced)
            }
            SeatCommand::AcceptSwap { vehicle, offer } => {
                let proposal = ctx.offers.offer(vehicle).ok_or(SeatError::OfferMissing)?;
                if proposal.order != offer || proposal.epoch != epoch {
                    return Err(SeatError::OfferStale);
                }
                if proposal.order.player == sender {
                    return Err(SeatError::OwnOffer);
                }
                let pair = ctx.swap_pair(vehicle, sender)?;
                if pair != (proposal.pilot, proposal.passenger) {
                    return Err(SeatError::OfferStale);
                }
                ctx.swap(vehicle, pair);
                Ok(SeatOutcome::Swapped)
            }
            SeatCommand::CancelSwap(v) => {
                ctx.swap_pair(v, sender)?;
                ctx.offers.offers.remove(&v);
                Ok(SeatOutcome::OfferCancelled)
            }
        }
    }
    /// Before existing Fleet driver-input collection / old stranded-seat
    /// cleanup. Keep occupied disconnected airborne/moving/unsafe seats
    /// reserved; no teleport. Neutralize pilot intent and permit stable rejoin.
    /// Existing solo/legacy vehicles without approved extra art stay old path.
    pub fn reconcile(
        &mut self,
        role: Role,
        epoch: u64,
        ctx: &mut SeatContext<'_>,
    ) -> Result<(), SeatError> {
        if role == Role::Guest {
            return Err(SeatError::NotAuthority);
        }
        self.refresh(ctx.offers, ctx.players, epoch);
        ctx.seats.validate_links(ctx.fleet, ctx.players)?;
        ctx.offers.offers.retain(|id, o| {
            ctx.fleet
                .all
                .get(id)
                .is_some_and(|v| parked(v) && v.driver == Some(Driver::Player(o.pilot)))
                && ctx.seats.passenger(*id) == Some(o.passenger)
        });
        let disconnected: Vec<_> = ctx
            .players
            .0
            .iter()
            .filter(|p| !p.connected)
            .filter_map(|p| Some((p.id, ctx.seats.seat_of(ctx.fleet, ctx.players, p.id)?)))
            .filter(|(_, s)| ctx.handles(s.vehicle))
            .collect();
        for (p, s) in disconnected {
            if s.role == SeatRole::Driver {
                if let Some(v) = ctx.fleet.all.get_mut(&s.vehicle) {
                    neutralize(v);
                }
            }
            let _ = ctx.exit(p);
        }
        Ok(())
    }
}

pub struct SeatContext<'a> {
    pub seats: &'a mut PassengerSeats,
    pub offers: &'a mut SeatOffers,
    pub fleet: &'a mut Fleet,
    pub players: &'a mut Players,
    pub layouts: &'a SeatLayouts,
    pub values: &'a Balancing,
    pub terrain: Option<&'a dyn ContactSurface>,
    pub home: Option<&'a HomeBase>,
}
fn parked(v: &Vehicle) -> bool {
    !v.flying && v.speed.is_finite() && v.speed.abs() <= STILL_EPS && !v.working
}
fn neutralize(v: &mut Vehicle) {
    v.intent = DriveIntent::default();
    v.working = false;
}
impl SeatContext<'_> {
    /// The central legacy Fleet must delegate ONLY these vehicles. A parked
    /// unsupported current production car keeps normal one-seat behavior.
    /// A missing-art previously occupied vehicle stays protected, never auto-eject.
    pub fn handles(&self, id: VehicleId) -> bool {
        self.seats.passenger(id).is_some()
            || self
                .fleet
                .all
                .get(&id)
                .is_some_and(|v| self.layouts.get(v.kind).is_some())
    }
    fn vehicle(&self, id: VehicleId) -> Result<&Vehicle, SeatError> {
        self.fleet.all.get(&id).ok_or(SeatError::UnknownVehicle)
    }
    fn check_art(&self, v: &Vehicle) -> Result<(), SeatError> {
        if !supported_kind(v.kind) {
            return Err(SeatError::UnsupportedKind);
        }
        self.layouts
            .get(v.kind)
            .map(|_| ())
            .ok_or(SeatError::MissingArt)
    }
    fn board(&mut self, sender: PlayerId, id: VehicleId) -> Result<SeatOutcome, SeatError> {
        let p = self.players.get(sender).ok_or(SeatError::UnknownPlayer)?;
        if p.vehicle.is_some() {
            return Err(SeatError::AlreadySeated);
        }
        let v = self.vehicle(id)?;
        self.check_art(v)?;
        if !parked(v) {
            return Err(SeatError::MovingOrFlying);
        }
        if !p.motion.grounded || !p.pose.pos.is_finite() {
            return Err(SeatError::NoSupport);
        }
        let terrain = self.terrain.ok_or(SeatError::NoSupport)?;
        let radius = terrain.reference_radius_m();
        let near = v.reach_m(p.pose.pos, radius);
        if !near.is_finite() || near > self.values.bewegung.interaktion_m {
            return Err(SeatError::OutOfReach);
        }
        let foot = p.pose.pos.try_normalize().ok_or(SeatError::NoSupport)?;
        let sample = terrain.sample(foot).ok_or(SeatError::NoSupport)?;
        if !dry(sample)
            || (sample.terrain_radius_m - p.pose.pos.length()).abs()
                > self.values.homebase.step_height_m
        {
            return Err(SeatError::NoSupport);
        }
        let role = match v.driver {
            Some(Driver::Helper) => return Err(SeatError::Helper),
            None => SeatRole::Driver,
            Some(Driver::Player(_)) if self.seats.passenger(id).is_none() => SeatRole::Passenger,
            _ => return Err(SeatError::Full),
        };
        let v = self.fleet.all.get_mut(&id).unwrap();
        if role == SeatRole::Driver {
            v.driver = Some(Driver::Player(sender));
            neutralize(v)
        } else {
            self.seats.by_vehicle.insert(id, sender);
        }
        let p = self.players.get_mut(sender).unwrap();
        p.vehicle = Some(id);
        p.pose.pos = v.pos;
        p.using_tool = false;
        p.reset_motion(v.pos.length());
        self.offers.clear();
        Ok(SeatOutcome::Boarded(role))
    }
    fn exit(&mut self, sender: PlayerId) -> Result<SeatOutcome, SeatError> {
        let seat = self
            .seats
            .seat_of(self.fleet, self.players, sender)
            .ok_or(SeatError::NotSeated)?;
        let v = self.vehicle(seat.vehicle)?;
        if !parked(v) {
            return Err(SeatError::MovingOrFlying);
        }
        let pose = safe_exit(
            v,
            seat.role,
            sender,
            self.fleet,
            self.players,
            self.values,
            self.terrain,
            self.home,
        )
        .ok_or(SeatError::NoSupport)?;
        let v = self.fleet.all.get_mut(&seat.vehicle).unwrap();
        if seat.role == SeatRole::Driver {
            v.driver = None;
            neutralize(v)
        } else {
            self.seats.by_vehicle.remove(&seat.vehicle);
        }
        let p = self.players.get_mut(sender).unwrap();
        p.vehicle = None;
        p.pose = pose;
        p.using_tool = false;
        p.reset_motion(pose.pos.length());
        self.offers.clear();
        Ok(SeatOutcome::Exited)
    }
    fn swap_pair(
        &self,
        id: VehicleId,
        sender: PlayerId,
    ) -> Result<(PlayerId, PlayerId), SeatError> {
        let v = self.vehicle(id)?;
        self.check_art(v)?;
        if !parked(v) {
            return Err(SeatError::MovingOrFlying);
        }
        let Some(Driver::Player(pilot)) = v.driver else {
            return Err(SeatError::NoPilot);
        };
        let passenger = self.seats.passenger(id).ok_or(SeatError::NoPassenger)?;
        if sender != pilot && sender != passenger {
            return Err(SeatError::Identity);
        }
        if [pilot, passenger]
            .into_iter()
            .any(|p| self.players.get(p).is_none_or(|s| !s.connected))
        {
            return Err(SeatError::NotConnected);
        }
        Ok((pilot, passenger))
    }
    fn swap(&mut self, id: VehicleId, (pilot, passenger): (PlayerId, PlayerId)) {
        let v = self.fleet.all.get_mut(&id).unwrap();
        v.driver = Some(Driver::Player(passenger));
        neutralize(v);
        self.seats.by_vehicle.insert(id, pilot);
        for player in [pilot, passenger] {
            let p = self.players.get_mut(player).unwrap();
            p.using_tool = false;
            p.pose.pos = v.pos;
            p.reset_motion(v.pos.length());
        }
        self.offers.clear();
    }
    fn take_driver(&mut self, sender: PlayerId) -> Result<SeatOutcome, SeatError> {
        let seat = self
            .seats
            .seat_of(self.fleet, self.players, sender)
            .filter(|s| s.role == SeatRole::Passenger)
            .ok_or(SeatError::NoPassenger)?;
        let v = self.vehicle(seat.vehicle)?;
        self.check_art(v)?;
        if !parked(v) {
            return Err(SeatError::MovingOrFlying);
        }
        if v.driver.is_some() {
            return Err(SeatError::Full);
        }
        let v = self.fleet.all.get_mut(&seat.vehicle).unwrap();
        v.driver = Some(Driver::Player(sender));
        neutralize(v);
        self.seats.by_vehicle.remove(&seat.vehicle);
        let p = self.players.get_mut(sender).unwrap();
        p.using_tool = false;
        p.pose.pos = v.pos;
        p.reset_motion(v.pos.length());
        self.offers.clear();
        Ok(SeatOutcome::TookDriver)
    }
    /// After actual movement: retain the existing logical absolute vehicle
    /// reference used by locomotion/saves, while distinct imported pelvis and
    /// camera anchors are strictly presentation. No player foot interpolation
    /// on the host into a pilot's steering geometry.
    pub fn sync_seated_players(&mut self) -> Result<(), SeatError> {
        self.seats.validate_links(self.fleet, self.players)?;
        for p in &mut self.players.0 {
            if let Some(id) = p.vehicle.filter(|id| {
                self.seats.passenger(*id).is_some()
                    || self
                        .fleet
                        .all
                        .get(id)
                        .is_some_and(|v| self.layouts.get(v.kind).is_some())
            }) {
                let v = &self.fleet.all[&id];
                p.pose.pos = v.pos;
                p.using_tool = false;
            }
        }
        Ok(())
    }
}
fn dry(s: super::terrain_contact::GroundSample) -> bool {
    s.terrain_radius_m.is_finite()
        && s.terrain_radius_m > 0.
        && s.water_radius_m
            .is_none_or(|w| w.is_finite() && w <= s.terrain_radius_m + STILL_EPS)
}
fn arc(a: DVec3, b: DVec3, r: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * r
}
fn offset(up: DVec3, tangent: DVec3, d: f64, r: f64) -> DVec3 {
    let (a, b) = (d / r).sin_cos();
    (up * b + tangent * a).normalize()
}
/// Concrete actual surface samples, not flat sphere, camera mesh or arbitrary
/// radius. Four directions and eight body-footprint probes. No shot into a
/// cliff, water, other hull/player or home: return None and stay seated.
fn safe_exit(
    v: &Vehicle,
    role: SeatRole,
    sender: PlayerId,
    fleet: &Fleet,
    players: &Players,
    values: &Balancing,
    terrain: Option<&dyn ContactSurface>,
    home: Option<&HomeBase>,
) -> Option<PlayerPose> {
    if !parked(v) {
        return None;
    }
    let terrain = terrain?;
    let radius = terrain.reference_radius_m();
    let footprint = values.homebase.collision_radius_m;
    let step = values.homebase.step_height_m;
    if !radius.is_finite()
        || radius <= 0.
        || !footprint.is_finite()
        || footprint <= 0.
        || !step.is_finite()
        || step <= 0.
    {
        return None;
    }
    let up = v.pos.try_normalize()?;
    let forward = tangent(v.forward, up);
    let right = forward.cross(up).normalize();
    let side = if role == SeatRole::Passenger {
        right
    } else {
        -right
    };
    let distance = v.kind.hull_radius_m() + footprint + step;
    for dir in [side, -side, -forward, forward] {
        let center = offset(up, dir, distance, radius);
        if fleet.all.values().any(|other| {
            other.id != v.id
                && arc(center, other.pos, radius) < other.kind.hull_radius_m() + footprint
        }) || players.0.iter().any(|p| {
            p.id != sender
                && p.connected
                && p.vehicle.is_none()
                && arc(center, p.pose.pos, radius) < 2. * footprint
        }) {
            continue;
        }
        let Some(floor) = terrain.sample(center).filter(|s| dry(*s)) else {
            continue;
        };
        let pos = center * floor.terrain_radius_m;
        if (floor.terrain_radius_m - v.pos.length()).abs() > step
            || home.is_some_and(|h| h.reserves_surface(pos, footprint))
        {
            continue;
        }
        // A short door-to-landing strip must also be actual dry support. Keep
        // the search in the adjacent hull clearance, not across a crater lip.
        let strip_ok = (0..=4).all(|i| {
            let d =
                v.kind.hull_radius_m() + (distance - v.kind.hull_radius_m()) * f64::from(i) / 4.;
            terrain
                .sample(offset(up, dir, d, radius))
                .is_some_and(|s| dry(s) && (s.terrain_radius_m - v.pos.length()).abs() <= step)
        });
        if !strip_ok {
            continue;
        }
        let t = center.any_orthonormal_vector();
        let u = center.cross(t);
        let mut safe = true;
        let mut hi = floor.terrain_radius_m;
        let mut lo = hi;
        for i in 0..8 {
            let (a, b) = (i as f64 * std::f64::consts::TAU / 8.).sin_cos();
            let Some(s) = terrain
                .sample(offset(center, t * a + u * b, footprint, radius))
                .filter(|s| dry(*s))
            else {
                safe = false;
                break;
            };
            hi = hi.max(s.terrain_radius_m);
            lo = lo.min(s.terrain_radius_m);
        }
        if safe && hi - lo <= step && (hi - v.pos.length()).abs() <= step {
            return Some(PlayerPose {
                pos: center * hi,
                look: tangent(forward, center),
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::WorldSeed,
        planet::{grid::PlanetGrid, ice::IceWorld, volume_round::VolumeRound},
        vehicles::terrain_contact::{GroundSample, VolumeContact},
    };
    fn settings() -> Balancing {
        Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap()
    }
    fn scene(passenger: bool, shift: f32, duplicate: bool) -> WorldAsset {
        let mut world = World::new();
        let root = world.spawn((Name::new("Ground"), Transform::IDENTITY)).id();
        let chassis = world
            .spawn((
                Name::new("Joint_Chassis"),
                Transform::from_xyz(shift, 0., 0.),
                ChildOf(root),
            ))
            .id();
        for (name, pos) in [
            ("Seat_Driver", Vec3::new(-0.52, 1.3, 0.)),
            ("Seat_Helper", Vec3::new(-0.52, 1.3, 0.)),
            ("Camera", Vec3::new(-0.52, 2.1, -0.15)),
        ] {
            world.spawn((
                Name::new(name),
                Transform::from_translation(pos),
                ChildOf(chassis),
            ));
        }
        if passenger {
            world.spawn((
                Name::new(PASSENGER_SEAT),
                Transform::from_xyz(0.52, 1.3, 0.),
                ChildOf(chassis),
            ));
            world.spawn((
                Name::new(PASSENGER_CAMERA),
                Transform::from_xyz(0.52, 2.1, -0.15),
                ChildOf(chassis),
            ));
        }
        if duplicate {
            world.spawn((
                Name::new(PASSENGER_SEAT),
                Transform::IDENTITY,
                ChildOf(chassis),
            ));
        }
        WorldAsset::new(world)
    }
    fn layouts(values: &Balancing, kind: VehicleKind) -> SeatLayouts {
        let a = scene(true, 0., false);
        let mut l = SeatLayouts::default();
        l.verify_lods(kind, [&a, &a, &a], values, true).unwrap();
        l
    }
    fn fixture(kind: VehicleKind, pos: DVec3, near: DVec3) -> (Fleet, Players) {
        let mut fleet = Fleet::default();
        let id = VehicleId(0);
        fleet.next = 1;
        fleet.all.insert(
            id,
            Vehicle {
                id,
                kind,
                pos,
                last_pos: pos,
                forward: DVec3::Z,
                speed: 0.,
                breite_stufe: 0,
                tempo_stufe: 0,
                driver: None,
                intent: DriveIntent::default(),
                energy: 20.,
                working: false,
                flying: false,
            },
        );
        let mut people = Players::default();
        for player in [PlayerId::HOST, PlayerId::GUEST] {
            people.join(
                player,
                PlayerPose {
                    pos: near,
                    look: DVec3::Z,
                },
            );
            people.get_mut(player).unwrap().motion.grounded = true;
        }
        (fleet, people)
    }
    struct TestSupport {
        radius: f64,
        depth: f64,
        water: bool,
    }
    impl ContactSurface for TestSupport {
        fn reference_radius_m(&self) -> f64 {
            self.radius
        }
        fn sample_step_m(&self) -> f64 {
            0.25
        }
        fn sample(&self, _: DVec3) -> Option<GroundSample> {
            Some(GroundSample {
                terrain_radius_m: self.radius - self.depth,
                water_radius_m: self.water.then_some(self.radius + 1.),
                cleared: true,
            })
        }
    }
    #[test]
    fn e205_shipped_nine_real_lods_have_only_exclusive_driver_helper_and_no_extra_anchors() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for kind in [
            VehicleKind::GKlasse,
            VehicleKind::Unimog,
            VehicleKind::Cessna,
        ] {
            for file in asset_paths(kind).unwrap() {
                let b = std::fs::read(root.join(file)).unwrap();
                assert_eq!(&b[..4], b"glTF");
                let n = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
                assert_eq!(&b[16..20], b"JSON");
                let text = std::str::from_utf8(&b[20..20 + n]).unwrap();
                assert!(
                    text.contains("\"Seat_Driver\"")
                        && text.contains("\"Seat_Helper\"")
                        && text.contains("\"Camera\"")
                );
                assert!(
                    !text.contains("\"Seat_Passenger\"") && !text.contains("\"Camera_Passenger\""),
                    "New model received; redo actual E205 visual/anchor approval and update this frozen absence witness: {file}"
                );
            }
        }
    }
    #[test]
    fn e205_imported_world_anchor_contract_missing_duplicate_parent_shift_and_review_gate() {
        let v = settings();
        let mut l = SeatLayouts::default();
        let a = scene(true, 0., false);
        let absent = scene(false, 0., false);
        let shifted = scene(true, 0.10, false);
        let duplicate = scene(true, 0., true);
        let kind = VehicleKind::GKlasse;
        assert_eq!(
            l.verify_lods(kind, [&absent, &absent, &absent], &v, true),
            Err(SeatError::AnchorMissing(PASSENGER_SEAT))
        );
        assert_eq!(
            l.verify_lods(kind, [&duplicate, &duplicate, &duplicate], &v, true),
            Err(SeatError::AnchorDuplicate(PASSENGER_SEAT))
        );
        assert_eq!(
            l.verify_lods(kind, [&a, &shifted, &a], &v, true),
            Err(SeatError::LodMismatch("Seat_Driver"))
        );
        assert_eq!(
            l.verify_lods(kind, [&a, &a, &a], &v, false),
            Err(SeatError::ArtNotReviewed)
        );
        assert!(l.get(kind).is_none());
        l.verify_lods(kind, [&a, &a, &a], &v, true).unwrap();
        assert_eq!(
            l.get(kind)
                .unwrap()
                .passenger_transform()
                .transform_point3(Vec3::ZERO),
            Vec3::new(0.52, 1.3, 0.)
        );
        l.revoke(kind);
        assert!(l.get(kind).is_none());
    }
    #[test]
    fn e205_host_atomic_board_consent_swap_flight_disconnect_rejoin_and_exit() {
        let values = settings();
        let r = f64::from(values.welt.radius_m);
        let v = VehicleId(0);
        let host = PlayerId::HOST;
        let guest = PlayerId::GUEST;
        let (mut fleet, mut players) = fixture(VehicleKind::Cessna, DVec3::Y * r, DVec3::Y * r);
        let l = layouts(&values, VehicleKind::Cessna);
        let mut seats = PassengerSeats::default();
        let mut offers = SeatOffers::default();
        let mut authority = SeatAuthority::default();
        let ground = TestSupport {
            radius: r,
            depth: 0.,
            water: false,
        };
        let mut ctx = SeatContext {
            seats: &mut seats,
            offers: &mut offers,
            fleet: &mut fleet,
            players: &mut players,
            layouts: &l,
            values: &values,
            terrain: Some(&ground),
            home: None,
        };
        let mut call = |ctx: &mut SeatContext<'_>, sender, seq, cmd| {
            authority.apply(
                Role::Host,
                sender,
                OrderId {
                    player: sender,
                    seq,
                },
                1,
                cmd,
                ctx,
            )
        };
        assert_eq!(
            call(&mut ctx, host, 1, SeatCommand::Board(v)),
            Ok(SeatOutcome::Boarded(SeatRole::Driver))
        );
        assert_eq!(
            call(&mut ctx, guest, 1, SeatCommand::Board(v)),
            Ok(SeatOutcome::Boarded(SeatRole::Passenger))
        );
        ctx.seats.validate_links(ctx.fleet, ctx.players).unwrap();
        let occupied_bytes = postcard::to_stdvec(ctx.seats).unwrap();
        let occupied_roundtrip: PassengerSeats = postcard::from_bytes(&occupied_bytes).unwrap();
        assert_eq!(occupied_roundtrip.passenger(v), Some(guest));
        occupied_roundtrip
            .validate_links(ctx.fleet, ctx.players)
            .unwrap();
        let mut bad = occupied_roundtrip.clone();
        bad.by_vehicle.insert(v, host);
        assert_eq!(
            bad.validate_links(ctx.fleet, ctx.players),
            Err(SeatError::CorruptLinks)
        );
        assert_eq!(
            ctx.seats.driver_for_controls(ctx.fleet, ctx.players, v),
            Some(host)
        );
        assert_eq!(
            ctx.seats
                .recovery_voters(ctx.fleet, ctx.players, v)
                .unwrap()
                .players()
                .collect::<Vec<_>>(),
            vec![host, guest]
        );
        assert_eq!(
            call(&mut ctx, guest, 1, SeatCommand::Board(v)),
            Err(SeatError::DuplicateOrder)
        );
        assert_eq!(
            call(&mut ctx, host, 2, SeatCommand::RequestSwap(v)),
            Ok(SeatOutcome::OfferPlaced)
        );
        let offer = ctx.offers.offer(v).unwrap().order;
        assert_eq!(
            call(
                &mut ctx,
                host,
                3,
                SeatCommand::AcceptSwap { vehicle: v, offer }
            ),
            Err(SeatError::OwnOffer)
        );
        assert_eq!(
            ctx.seats.driver_for_controls(ctx.fleet, ctx.players, v),
            Some(host)
        );
        ctx.fleet.all.get_mut(&v).unwrap().intent = DriveIntent {
            throttle: 1.,
            work: true,
            ..default()
        };
        assert_eq!(
            call(
                &mut ctx,
                guest,
                2,
                SeatCommand::AcceptSwap { vehicle: v, offer }
            ),
            Ok(SeatOutcome::Swapped)
        );
        assert_eq!(
            ctx.seats.driver_for_controls(ctx.fleet, ctx.players, v),
            Some(guest)
        );
        assert_eq!(ctx.seats.passenger(v), Some(host));
        assert_eq!(ctx.fleet.all[&v].intent, DriveIntent::default());
        ctx.fleet.all.get_mut(&v).unwrap().flying = true;
        assert_eq!(
            call(&mut ctx, host, 4, SeatCommand::Exit),
            Err(SeatError::MovingOrFlying)
        );
        drop(call);
        ctx.players.get_mut(guest).unwrap().connected = false;
        ctx.fleet.all.get_mut(&v).unwrap().intent = DriveIntent {
            throttle: 1.,
            ..default()
        };
        let before = ctx.players.get(guest).unwrap().pose;
        authority.connection_changed(ctx.offers, guest, false);
        authority.reconcile(Role::Host, 1, &mut ctx).unwrap();
        assert_eq!(ctx.players.get(guest).unwrap().pose, before);
        assert_eq!(ctx.players.get(guest).unwrap().vehicle, Some(v));
        assert_eq!(ctx.fleet.all[&v].driver, Some(Driver::Player(guest)));
        assert!(
            ctx.seats
                .driver_for_controls(ctx.fleet, ctx.players, v)
                .is_none()
        );
        assert_eq!(ctx.fleet.all[&v].intent, DriveIntent::default());
        assert_eq!(
            ctx.seats.recovery_voters(ctx.fleet, ctx.players, v),
            Err(SeatError::NotConnected)
        );
        ctx.players.join(guest, before);
        authority.connection_changed(ctx.offers, guest, true);
        assert_eq!(
            ctx.seats.driver_for_controls(ctx.fleet, ctx.players, v),
            Some(guest)
        );
        ctx.fleet.all.get_mut(&v).unwrap().flying = false;
        assert_eq!(
            authority.apply(
                Role::Guest,
                guest,
                OrderId {
                    player: guest,
                    seq: 7
                },
                1,
                SeatCommand::Exit,
                &mut ctx
            ),
            Err(SeatError::NotAuthority)
        );
        assert_eq!(
            authority.apply(
                Role::Host,
                guest,
                OrderId {
                    player: host,
                    seq: 8
                },
                1,
                SeatCommand::Exit,
                &mut ctx
            ),
            Err(SeatError::Identity)
        );
        assert_eq!(
            authority.apply(
                Role::Host,
                guest,
                OrderId {
                    player: guest,
                    seq: 1
                },
                1,
                SeatCommand::Exit,
                &mut ctx
            ),
            Ok(SeatOutcome::Exited)
        );
        assert_eq!(ctx.seats.passenger(v), Some(host));
        assert!(ctx.fleet.all[&v].driver.is_none());
        assert_eq!(ctx.players.get(guest).unwrap().vehicle, None);
        assert!((ctx.players.get(guest).unwrap().pose.pos.length() - r).abs() < 1e-6);
        assert_eq!(
            authority.apply(
                Role::Host,
                host,
                OrderId {
                    player: host,
                    seq: 5
                },
                1,
                SeatCommand::TakeVacantDriver,
                &mut ctx
            ),
            Ok(SeatOutcome::TookDriver)
        );
        ctx.seats.validate_links(ctx.fleet, ctx.players).unwrap();
        assert_eq!(
            ctx.seats.driver_for_controls(ctx.fleet, ctx.players, v),
            Some(host)
        );
        let bytes = postcard::to_stdvec(ctx.seats).unwrap();
        let roundtrip: PassengerSeats = postcard::from_bytes(&bytes).unwrap();
        roundtrip.validate_links(ctx.fleet, ctx.players).unwrap();
    }
    #[test]
    fn e205_no_missing_art_or_unsafe_exit_and_rejoin_invalidates_old_offer() {
        let values = settings();
        let r = f64::from(values.welt.radius_m);
        let v = VehicleId(0);
        let host = PlayerId::HOST;
        let guest = PlayerId::GUEST;
        let (mut fleet, mut players) = fixture(VehicleKind::Unimog, DVec3::Y * r, DVec3::Y * r);
        let missing = SeatLayouts::default();
        let real = layouts(&values, VehicleKind::Unimog);
        let mut seats = PassengerSeats::default();
        let mut offers = SeatOffers::default();
        let mut a = SeatAuthority::default();
        let ground = TestSupport {
            radius: r,
            depth: 0.,
            water: false,
        };
        let cliff = TestSupport {
            radius: r,
            depth: 8.,
            water: false,
        };
        let wet = TestSupport {
            radius: r,
            depth: 0.,
            water: true,
        };
        let mut c = SeatContext {
            seats: &mut seats,
            offers: &mut offers,
            fleet: &mut fleet,
            players: &mut players,
            layouts: &missing,
            values: &values,
            terrain: Some(&ground),
            home: None,
        };
        let order = |player, seq| OrderId { player, seq };
        assert!(!c.handles(v));
        assert_eq!(
            a.apply(
                Role::Host,
                host,
                order(host, 1),
                2,
                SeatCommand::Board(v),
                &mut c
            ),
            Err(SeatError::MissingArt)
        );
        assert!(c.fleet.all[&v].driver.is_none());
        c.layouts = &real;
        a.apply(
            Role::Host,
            host,
            order(host, 2),
            2,
            SeatCommand::Board(v),
            &mut c,
        )
        .unwrap();
        a.apply(
            Role::Host,
            guest,
            order(guest, 1),
            2,
            SeatCommand::Board(v),
            &mut c,
        )
        .unwrap();
        a.apply(
            Role::Host,
            host,
            order(host, 3),
            2,
            SeatCommand::RequestSwap(v),
            &mut c,
        )
        .unwrap();
        let offer = c.offers.offer(v).unwrap().order;
        a.connection_changed(c.offers, guest, false);
        a.connection_changed(c.offers, guest, true);
        assert_eq!(
            a.apply(
                Role::Host,
                guest,
                order(guest, 1),
                2,
                SeatCommand::AcceptSwap { vehicle: v, offer },
                &mut c
            ),
            Err(SeatError::OfferMissing)
        );
        c.terrain = Some(&cliff);
        assert_eq!(
            a.apply(
                Role::Host,
                guest,
                order(guest, 2),
                2,
                SeatCommand::Exit,
                &mut c
            ),
            Err(SeatError::NoSupport)
        );
        c.terrain = Some(&wet);
        assert_eq!(
            a.apply(
                Role::Host,
                guest,
                order(guest, 3),
                2,
                SeatCommand::Exit,
                &mut c
            ),
            Err(SeatError::NoSupport)
        );
        assert_eq!(c.seats.passenger(v), Some(guest));
        c.terrain = Some(&ground);
        a.apply(
            Role::Host,
            guest,
            order(guest, 4),
            2,
            SeatCommand::Exit,
            &mut c,
        )
        .unwrap();
        assert_eq!(c.players.get(guest).unwrap().vehicle, None);
    }
    #[test]
    fn e205_actual_seed42_volume_contact_safe_exit_uses_real_surface() {
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let round = VolumeRound::new(profile, &grid, &home).unwrap();
        let up = round.relief.start_direction();
        let radius = round.outer_radius(&grid, up).unwrap();
        let terrain = VolumeContact {
            grid: &grid,
            volume: &round,
        };
        let pos = up * radius;
        let (fleet, players) = fixture(VehicleKind::GKlasse, pos, pos);
        let v = &fleet.all[&VehicleId(0)];
        let p = safe_exit(
            v,
            SeatRole::Passenger,
            PlayerId::GUEST,
            &fleet,
            &players,
            &values,
            Some(&terrain),
            None,
        )
        .expect("secure actual virgin ice support");
        let sample = terrain.sample(p.pos.normalize()).unwrap();
        assert!((p.pos.length() - sample.terrain_radius_m).abs() <= values.homebase.step_height_m);
        assert!(p.pos.distance(pos) > v.kind.hull_radius_m());
    }
}
