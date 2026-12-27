//! Volatile, confirmed-ID-only volume motion lane. It cannot create an
//! actor/vehicle, change ownership, transfer money, or advance terrain time.
//! One independent credit limits queued data even when the terrain ACK stalls.
use crate::{
    planet::ice::IceWorld,
    session::{GameState, LocalPlayer, Players, Role, SnapshotEpoch, types::*},
    vehicles::fleet::{Driver, Fleet, Vehicle, VehicleKind},
};
use bevy::{math::DVec3, prelude::*};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{Error, SeqAccess, Visitor},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    ops::Bound::{Excluded, Included, Unbounded},
};

pub(in crate::net) const MAX_POSE_BYTES: usize = 16 << 10;
const MAX_VEHICLE_ROWS: usize = 64;
const MAX_TRACKED_VEHICLES: usize = 256;
const EVERY_TICKS: u64 = 2; // at the existing 30Hz authoritative tick: max 15Hz

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::net) struct PoseId {
    pub epoch: u64,
    pub tick: u64,
}

/// The seat and driver/kind/mode tags are MATCH GUARDS, never assignments.
/// MotionState is only movement/animation state, not held actions or tool aim.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct PlayerMotion {
    id: PlayerId,
    seat: Option<VehicleId>,
    pose: PlayerPose,
    motion: MotionState,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct VehicleMotion {
    id: VehicleId,
    kind: VehicleKind,
    driver: Option<Driver>,
    flying: bool,
    pos: DVec3,
    last_pos: DVec3,
    forward: DVec3,
    speed: f64,
}
impl From<&Vehicle> for VehicleMotion {
    fn from(v: &Vehicle) -> Self {
        Self {
            id: v.id,
            kind: v.kind,
            driver: v.driver,
            flying: v.flying,
            pos: v.pos,
            last_pos: v.last_pos,
            forward: v.forward,
            speed: v.speed,
        }
    }
}
fn finite(v: DVec3) -> bool {
    v.is_finite() && v.length_squared().is_finite()
}
fn position(v: DVec3) -> bool {
    finite(v) && v.length_squared() > 0.
}
impl PlayerMotion {
    fn valid(&self) -> bool {
        matches!(self.id, PlayerId::HOST | PlayerId::GUEST)
            && position(self.pose.pos)
            && finite(self.pose.look)
            && finite(self.motion.velocity)
            && self.motion.vertical_m_s.is_finite()
            && self.motion.land_speed_m_s.is_finite()
    }
    fn apply(self, world: &mut World) -> bool {
        let Some(mut players) = world.get_resource_mut::<Players>() else {
            return false;
        };
        let Some(p) = players
            .get_mut(self.id)
            .filter(|p| p.connected && p.vehicle == self.seat)
        else {
            return false;
        };
        p.pose = self.pose;
        p.motion = self.motion;
        true
    }
}
impl VehicleMotion {
    fn valid(&self) -> bool {
        position(self.pos)
            && finite(self.last_pos)
            && finite(self.forward)
            && self.speed.is_finite()
            && !matches!(self.driver,Some(Driver::Player(id)) if !matches!(id,PlayerId::HOST|PlayerId::GUEST))
    }
    fn apply(self, world: &mut World) -> bool {
        let Some(mut fleet) = world.get_resource_mut::<Fleet>() else {
            return false;
        };
        let confirmed_limit = fleet.next;
        let Some(v) = fleet.all.get_mut(&self.id).filter(|v| {
            self.id.0 < confirmed_limit
                && v.id == self.id
                && v.kind == self.kind
                && v.driver == self.driver
                && v.flying == self.flying
        }) else {
            return false;
        };
        v.pos = self.pos;
        v.last_pos = self.last_pos;
        v.forward = self.forward;
        v.speed = self.speed;
        true
    }
}
// Do not allocate an unbounded Vec from an untrusted length hint. Fixed wire
// row limit applies even before outer message byte/semantic validation.
fn bounded_vehicles<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<VehicleMotion>, D::Error> {
    struct Rows;
    impl<'de> Visitor<'de> for Rows {
        type Value = Vec<VehicleMotion>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "at most {MAX_VEHICLE_ROWS} pose rows")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let hint = seq.size_hint().unwrap_or(0);
            if hint > MAX_VEHICLE_ROWS {
                return Err(A::Error::custom("Zu viele Fahrzeugposen"));
            }
            let mut rows = Vec::with_capacity(hint);
            while let Some(row) = seq.next_element()? {
                if rows.len() == MAX_VEHICLE_ROWS {
                    return Err(A::Error::custom("Zu viele Fahrzeugposen"));
                }
                rows.push(row);
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(Rows)
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(in crate::net) struct PoseFrame {
    pub id: PoseId,
    players: [Option<PlayerMotion>; 2],
    #[serde(deserialize_with = "bounded_vehicles")]
    vehicles: Vec<VehicleMotion>,
}
impl PoseFrame {
    fn valid(&self) -> bool {
        self.id.epoch != 0
            && self
                .players
                .iter()
                .zip([PlayerId::HOST, PlayerId::GUEST])
                .all(|(p, id)| p.is_none_or(|p| p.id == id && p.valid()))
            && self.vehicles.len() <= MAX_VEHICLE_ROWS
            && self.vehicles.windows(2).all(|p| p[0].id < p[1].id)
            && self.vehicles.iter().all(VehicleMotion::valid)
    }
}

#[derive(Default)]
pub(in crate::net) struct HostPose {
    pending: Option<PoseId>,
    last_sent: Option<u64>,
    cursor: Option<VehicleId>,
    refresh: bool,
}
impl HostPose {
    pub fn next(&mut self, world: &World, epoch: u64, tick: u64) -> Option<PoseFrame> {
        if self.pending.is_some()
            || self
                .last_sent
                .is_some_and(|last| tick.saturating_sub(last) < EVERY_TICKS)
        {
            return None;
        }
        let players = world.get_resource::<Players>()?;
        let rows = [PlayerId::HOST, PlayerId::GUEST].map(|id| {
            players
                .get(id)
                .filter(|p| p.connected)
                .map(|p| PlayerMotion {
                    id,
                    seat: p.vehicle,
                    pose: p.pose,
                    motion: p.motion,
                })
                .filter(PlayerMotion::valid)
        });
        let mut vehicles = Vec::new();
        if let Some(fleet) = world.get_resource::<Fleet>() {
            // Confirmed player-driven vehicles first. Rotate all remaining
            // owners/parked/automated vehicles deterministically and examine
            // at most one bounded batch per transmission. Include final stop
            // poses, not just moving actors. No clone of the entire Fleet.
            let seats: BTreeSet<_> = rows.iter().flatten().filter_map(|p| p.seat).collect();
            for id in &seats {
                if let Some(v) = fleet
                    .all
                    .get(id)
                    .map(VehicleMotion::from)
                    .filter(|v| v.id == *id && v.valid())
                {
                    vehicles.push(v);
                }
            }
            let forward = fleet
                .all
                .range((self.cursor.map_or(Unbounded, Excluded), Unbounded));
            let wrap = fleet.all.range((
                Unbounded,
                self.cursor.map_or(Excluded(VehicleId(0)), Included),
            ));
            for (&id, v) in forward.chain(wrap).take(MAX_VEHICLE_ROWS) {
                if vehicles.len() == MAX_VEHICLE_ROWS {
                    break;
                }
                self.cursor = Some(id);
                if seats.contains(&id) {
                    continue;
                }
                let m = VehicleMotion::from(v);
                if m.id == id && m.valid() {
                    vehicles.push(m);
                }
            }
            vehicles.sort_by_key(|v| v.id);
        }
        if rows.iter().all(Option::is_none) && vehicles.is_empty() {
            return None;
        }
        let id = PoseId { epoch, tick };
        let frame = PoseFrame {
            id,
            players: rows,
            vehicles,
        };
        if !frame.valid() {
            return None;
        }
        self.pending = Some(id);
        self.last_sent = Some(tick);
        // StateSender's baseline has not changed. A subsequent atomic delta
        // must explicitly reconfirm both resources even when all motion has
        // returned byte-for-byte to that earlier baseline.
        self.refresh = true;
        Some(frame)
    }
    pub fn ack(&mut self, id: PoseId) {
        if self.pending == Some(id) {
            self.pending = None;
        }
    }
    pub fn refresh_needed(&self) -> bool {
        self.refresh
    }
    pub fn atomic_captured(&mut self) {
        self.refresh = false;
    }
}

#[derive(Clone, Copy)]
struct Timed<T> {
    tick: u64,
    row: T,
}
#[derive(Default)]
pub(in crate::net) struct GuestPose {
    local_epoch: Option<u64>,
    last_tick: Option<u64>,
    players: [Option<Timed<PlayerMotion>>; 2],
    vehicles: BTreeMap<VehicleId, Timed<VehicleMotion>>,
}
impl GuestPose {
    pub fn activate(&mut self, world: &World) {
        *self = Self {
            local_epoch: Some(world.resource::<SnapshotEpoch>().0),
            ..default()
        };
    }
    fn current(&self, world: &World) -> bool {
        self.local_epoch == Some(world.resource::<SnapshotEpoch>().0)
            && *world.resource::<Role>() == Role::Guest
            && world.resource::<LocalPlayer>().0 == PlayerId::GUEST
            && *world.resource::<State<GameState>>().get() == GameState::Playing
            && matches!(
                world.resource::<NextState<GameState>>(),
                NextState::Unchanged
            )
    }
    /// Valid current-generation frames receive a credit even when stale or all
    /// IDs are unknown/unconfirmed. Never cache or apply unknown/mismatched
    /// rows. The bounded cache contains only rows actually applied to ECS.
    pub fn receive(
        &mut self,
        world: &mut World,
        epoch: u64,
        frame: PoseFrame,
        wire_bytes: usize,
    ) -> Result<Option<PoseId>, String> {
        if frame.id.epoch != epoch || !self.current(world) {
            return Ok(None);
        }
        if wire_bytes > MAX_POSE_BYTES || !frame.valid() {
            return Err("Ungültiger Positionsstrom.".into());
        }
        let id = frame.id;
        let committed = world
            .resource::<IceWorld>()
            .volume()
            .ok_or("Positionsstrom ohne Volumenwelt")?
            .simulation_tick;
        if id.tick <= committed
            || self
                .last_tick
                .is_some_and(|last| id.tick.saturating_sub(last) < EVERY_TICKS)
        {
            return Ok(Some(id));
        }
        self.last_tick = Some(id.tick);
        for (i, p) in frame.players.into_iter().enumerate() {
            if let Some(p) = p
                && p.apply(world)
            {
                self.players[i] = Some(Timed {
                    tick: id.tick,
                    row: p,
                });
            }
        }
        for v in frame.vehicles {
            // Never evict an already applied newer row to make room: a late
            // atomic delta must not regress it. Excess new IDs wait for the
            // next atomic commit to retire older tracked rows.
            if self.vehicles.len() >= MAX_TRACKED_VEHICLES && !self.vehicles.contains_key(&v.id) {
                continue;
            }
            if v.apply(world) {
                self.vehicles.insert(
                    v.id,
                    Timed {
                        tick: id.tick,
                        row: v,
                    },
                );
            }
        }
        Ok(Some(id))
    }
    /// Called only after the existing atomic terrain/account/typed-state
    /// validation+install succeeds. Keep newer motion for *matching confirmed*
    /// IDs; never restore a row across a seat/driver/flight-mode change.
    pub fn after_atomic(&mut self, world: &mut World, tick: u64) {
        if !self.current(world) {
            *self = Self::default();
            return;
        }
        for slot in &mut self.players {
            if slot.is_some_and(|p| p.tick <= tick || !p.row.apply(world)) {
                *slot = None;
            }
        }
        self.vehicles
            .retain(|_, v| v.tick > tick && v.row.apply(world));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{Balancing, strata::WorldSeed},
        economy::ledger::Ledger,
        game::home_base::HomeBase,
        planet::{grid::PlanetGrid, volume_round::VolumeRound},
        shop::Inventory,
    };

    fn vehicle(id: u32) -> Vehicle {
        Vehicle {
            id: VehicleId(id),
            kind: VehicleKind::Hovercraft,
            pos: DVec3::Y * 102.,
            last_pos: DVec3::Y * 102.,
            forward: DVec3::X,
            speed: 0.,
            breite_stufe: 1,
            tempo_stufe: 2,
            driver: Some(Driver::Helper),
            intent: DriveIntent::default(),
            energy: 7.,
            working: false,
            flying: false,
        }
    }
    fn world() -> World {
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let profile = strata.unwrap().freeze(WorldSeed(77), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        ice.install_volume(volume);
        let mut players = Players::default();
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            players.join(
                id,
                PlayerPose {
                    pos: DVec3::Y * 102.,
                    look: DVec3::X,
                },
            );
        }
        let mut fleet = Fleet::default();
        fleet.next = 2;
        fleet.all.insert(VehicleId(0), vehicle(0));
        fleet.all.insert(VehicleId(1), vehicle(1));
        let mut w = World::new();
        w.insert_resource(ice);
        w.insert_resource(Role::Guest);
        w.insert_resource(LocalPlayer(PlayerId::GUEST));
        w.insert_resource(SnapshotEpoch(4));
        w.insert_resource(State::new(GameState::Playing));
        w.insert_resource(NextState::<GameState>::Unchanged);
        w.insert_resource(players);
        w.insert_resource(fleet);
        w.insert_resource(Ledger::default());
        w.insert_resource(Inventory::default());
        w
    }
    #[test]
    fn e228_pose_credit_generation_rate_and_bounded_codec() {
        let mut w = world();
        // Large synthetic fleet solely for deterministic selection bounds.
        for id in 2..200 {
            w.resource_mut::<Fleet>()
                .all
                .insert(VehicleId(id), vehicle(id));
        }
        w.resource_mut::<Fleet>().next = 200;
        let mut sender = HostPose::default();
        let first = sender.next(&w, 7, 10).unwrap();
        assert_eq!(first.vehicles.len(), MAX_VEHICLE_ROWS);
        assert!(sender.refresh_needed());
        assert!(postcard::to_stdvec(&first).unwrap().len() < MAX_POSE_BYTES - 4);
        assert!(
            sender.next(&w, 7, 200).is_none(),
            "no queued second pose without its own ACK"
        );
        sender.ack(PoseId {
            epoch: 6,
            tick: first.id.tick,
        });
        assert!(
            sender.next(&w, 7, 200).is_none(),
            "old generation ACK cannot grant credit"
        );
        sender.ack(first.id);
        assert!(
            sender.next(&w, 7, 11).is_none(),
            "15Hz authoritative tick cap"
        );
        let second = sender.next(&w, 7, 12).unwrap();
        assert_ne!(
            first.vehicles[0].id, second.vehicles[0].id,
            "bounded stable round-robin"
        );
        sender.ack(first.id);
        assert!(
            sender.next(&w, 7, 14).is_none(),
            "old same-generation ACK cannot release new credit"
        );
        sender.ack(second.id);
        sender.atomic_captured();
        assert!(!sender.refresh_needed());
        let mut oversized = first.clone();
        oversized.vehicles.push(first.vehicles[0]);
        assert!(
            postcard::from_bytes::<PoseFrame>(&postcard::to_stdvec(&oversized).unwrap()).is_err()
        );
        assert_eq!(
            postcard::from_bytes::<PoseFrame>(&postcard::to_stdvec(&second).unwrap()).unwrap(),
            second
        );
        // A real generation reset (as HostDepth::reset does) accepts only
        // the new exact id, even if a stale prior tick number is equal.
        let mut replacement = HostPose::default();
        let new = replacement.next(&w, 8, 12).unwrap();
        replacement.ack(second.id);
        assert!(replacement.next(&w, 8, 14).is_none());
        replacement.ack(new.id);
        assert!(replacement.next(&w, 8, 14).is_some());
    }
    #[test]
    fn e228_pose_tracked_rows_are_bounded_without_eviction_regression() {
        let mut w = world();
        for id in 2..(MAX_TRACKED_VEHICLES + MAX_VEHICLE_ROWS) as u32 {
            w.resource_mut::<Fleet>()
                .all
                .insert(VehicleId(id), vehicle(id));
        }
        w.resource_mut::<Fleet>().next = (MAX_TRACKED_VEHICLES + MAX_VEHICLE_ROWS) as u32;
        let mut guest = GuestPose::default();
        guest.activate(&w);
        for batch in 0..5 {
            let start = batch * MAX_VEHICLE_ROWS;
            let vehicles = (start..start + MAX_VEHICLE_ROWS)
                .map(|id| {
                    let mut row =
                        VehicleMotion::from(&w.resource::<Fleet>().all[&VehicleId(id as u32)]);
                    row.pos += DVec3::X;
                    row
                })
                .collect();
            guest
                .receive(
                    &mut w,
                    3,
                    PoseFrame {
                        id: PoseId {
                            epoch: 3,
                            tick: 2 + 2 * batch as u64,
                        },
                        players: [None, None],
                        vehicles,
                    },
                    1000,
                )
                .unwrap();
        }
        assert_eq!(guest.vehicles.len(), MAX_TRACKED_VEHICLES);
        let first = guest.vehicles[&VehicleId(0)].row.pos;
        assert_eq!(
            w.resource::<Fleet>().all[&VehicleId(MAX_TRACKED_VEHICLES as u32)].pos,
            vehicle(MAX_TRACKED_VEHICLES as u32).pos
        );
        // Emulated older atomic position install for the first tracked row:
        // capacity pressure did not evict its newer pose.
        w.resource_mut::<Fleet>()
            .all
            .get_mut(&VehicleId(0))
            .unwrap()
            .pos = vehicle(0).pos;
        guest.after_atomic(&mut w, 1);
        assert_eq!(w.resource::<Fleet>().all[&VehicleId(0)].pos, first);
        guest.after_atomic(&mut w, 10);
        assert!(guest.vehicles.is_empty());
    }

    #[test]
    fn e228_pose_only_confirmed_motion_and_late_atomic_identity_guards() {
        let mut w = world();
        let mut guest = GuestPose::default();
        guest.activate(&w);
        let mut before = w.resource::<Fleet>().all[&VehicleId(0)].clone();
        let old_players = w.resource::<Players>().clone();
        let mut p = PlayerMotion {
            id: PlayerId::HOST,
            seat: None,
            pose: old_players.get(PlayerId::HOST).unwrap().pose,
            motion: MotionState::default(),
        };
        p.pose.pos += DVec3::X;
        p.motion.step_seq = 5;
        let mut g = p;
        g.id = PlayerId::GUEST;
        g.seat = Some(VehicleId(999));
        let mut v = VehicleMotion::from(&before);
        v.pos += DVec3::Z;
        v.speed = 3.;
        let mut wrong = VehicleMotion::from(&w.resource::<Fleet>().all[&VehicleId(1)]);
        wrong.driver = None;
        wrong.pos += DVec3::Z;
        let unknown = VehicleMotion::from(&vehicle(99));
        let frame = PoseFrame {
            id: PoseId { epoch: 9, tick: 10 },
            players: [Some(p), Some(g)],
            vehicles: vec![v, wrong, unknown],
        };
        let ledger = postcard::to_stdvec(w.resource::<Ledger>()).unwrap();
        let stock = postcard::to_stdvec(w.resource::<Inventory>()).unwrap();
        assert!(
            guest
                .receive(&mut w, 9, frame.clone(), 1000)
                .unwrap()
                .is_some()
        );
        assert_eq!(
            w.resource::<Players>().get(PlayerId::HOST).unwrap().pose,
            p.pose
        );
        assert_eq!(
            w.resource::<Players>().get(PlayerId::GUEST),
            old_players.get(PlayerId::GUEST)
        );
        before.pos = v.pos;
        before.speed = v.speed;
        assert_eq!(&w.resource::<Fleet>().all[&VehicleId(0)], &before);
        assert_eq!(w.resource::<Fleet>().all[&VehicleId(1)], vehicle(1));
        assert_eq!(w.resource::<Fleet>().all.len(), 2);
        assert_eq!(w.resource::<Fleet>().next, 2);
        assert_eq!(postcard::to_stdvec(w.resource::<Ledger>()).unwrap(), ledger);
        assert_eq!(
            postcard::to_stdvec(w.resource::<Inventory>()).unwrap(),
            stock
        );
        assert_eq!(
            w.resource::<IceWorld>().volume().unwrap().simulation_tick,
            0
        );
        // Validate *all* rows before touching any; malformed optional data
        // cannot partially move a legitimate actor.
        let mut invalid = frame.clone();
        invalid.id.tick = 12;
        invalid.players[0].as_mut().unwrap().pose.pos += DVec3::Z;
        invalid.vehicles[0].speed = f64::NAN;
        assert!(guest.receive(&mut w, 9, invalid, 1000).is_err());
        assert_eq!(
            w.resource::<Players>().get(PlayerId::HOST).unwrap().pose,
            p.pose
        );
        let mut stale = frame.clone();
        stale.id.tick = 8;
        stale.players[0].as_mut().unwrap().pose.pos -= DVec3::X;
        guest.receive(&mut w, 9, stale, 1000).unwrap();
        guest.receive(&mut w, 9, frame.clone(), 1000).unwrap();
        assert_eq!(
            w.resource::<Players>().get(PlayerId::HOST).unwrap().pose,
            p.pose
        );
        // Emulate successful typed install of an older atomic delta. All
        // non-motion fields from the new confirmed state stay exactly as-is.
        w.insert_resource(old_players.clone());
        let mut changed = vehicle(0);
        changed.energy = 4.;
        changed.tempo_stufe = 3;
        w.resource_mut::<Fleet>()
            .all
            .insert(VehicleId(0), changed.clone());
        guest.after_atomic(&mut w, 8);
        changed.pos = v.pos;
        changed.speed = v.speed;
        assert_eq!(w.resource::<Fleet>().all[&VehicleId(0)], changed);
        assert_eq!(
            w.resource::<Players>().get(PlayerId::HOST).unwrap().pose,
            p.pose
        );
        // A later confirmed ownership or seating change invalidates old
        // motion instead of attaching it to a new driver/passenger.
        w.resource_mut::<Fleet>()
            .all
            .get_mut(&VehicleId(0))
            .unwrap()
            .driver = Some(Driver::Player(PlayerId::HOST));
        w.resource_mut::<Fleet>()
            .all
            .get_mut(&VehicleId(0))
            .unwrap()
            .pos = DVec3::X * 102.;
        let mut players = w.resource_mut::<Players>();
        let host = players.get_mut(PlayerId::HOST).unwrap();
        host.vehicle = Some(VehicleId(0));
        host.pose = old_players.get(PlayerId::HOST).unwrap().pose;
        drop(players);
        guest.after_atomic(&mut w, 9);
        assert_eq!(
            w.resource::<Fleet>().all[&VehicleId(0)].pos,
            DVec3::X * 102.
        );
        assert_eq!(
            w.resource::<Fleet>().all[&VehicleId(0)].driver,
            Some(Driver::Player(PlayerId::HOST))
        );
        assert_eq!(
            w.resource::<Players>().get(PlayerId::HOST).unwrap().vehicle,
            Some(VehicleId(0))
        );
        assert!(guest.vehicles.is_empty() && guest.players.iter().all(Option::is_none));
        let mut next = frame.clone();
        next.id.tick = 14;
        assert_eq!(
            guest.receive(&mut w, 10, next.clone(), 1000).unwrap(),
            None,
            "old network epoch"
        );
        w.resource_mut::<SnapshotEpoch>().0 = 5;
        assert_eq!(
            guest.receive(&mut w, 9, next, 1000).unwrap(),
            None,
            "old installed local epoch"
        );
    }
}
