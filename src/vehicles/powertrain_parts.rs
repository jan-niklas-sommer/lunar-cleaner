//! E132 fictional vehicle component upgrades, separate from E28 Tempo/Breite.
//! One frozen campaign price curve, one host ledger, absolute target ranks.
//! Game-only abstractions; neither a second drivetrain nor a vehicle engineering spec.
use crate::{
    balancing::{
        Balancing, RoadSettings, VehicleSettings,
        campaign::{CampaignSettings, PurchaseCurve},
    },
    economy::ledger::{BuyError, Ledger},
    session::{
        Players, Role,
        types::{OrderId, VehicleId},
    },
    vehicles::{
        fleet::{Fleet, Vehicle, VehicleKind},
        gearbox::RoadTelemetry,
    },
};
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MAGIC: &[u8; 4] = b"PT01";
const VERSION: u16 = 1;
pub const MAX_SNAPSHOT_BYTES: usize = 16 << 20;
const MAX_ROWS: usize = 100_000;
// Reject invalid/custom overflow rather than silently clamp a paid effect.
const MAX_COMPONENT_FACTOR: f64 = 4.;
const MAX_DRIVE_FACTOR: f64 = 4.;
const MAX_COMPOSED_STORE_FACTOR: f64 = 16.;
const PARKED_SPEED_M_S: f64 = 0.035;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Part {
    Motor,
    Turbo,
    Tank,
}
impl Part {
    pub const ALL: [Self; 3] = [Self::Motor, Self::Turbo, Self::Tank];
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartRanks {
    pub motor: u8,
    pub turbo: u8,
    pub tank: u8,
}
impl PartRanks {
    pub fn rank(self, p: Part) -> u8 {
        match p {
            Part::Motor => self.motor,
            Part::Turbo => self.turbo,
            Part::Tank => self.tank,
        }
    }
    fn set(&mut self, p: Part, rank: u8) {
        match p {
            Part::Motor => self.motor = rank,
            Part::Turbo => self.turbo = rank,
            Part::Tank => self.tank = rank,
        }
    }
    fn valid(self) -> bool {
        Part::ALL.into_iter().all(|p| self.rank(p) <= 3)
    }
    fn empty(self) -> bool {
        self == Self::default()
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rules {
    motor: PurchaseCurve,
    turbo: PurchaseCurve,
    tank: PurchaseCurve,
}
impl Rules {
    fn from_campaign(c: &CampaignSettings) -> Result<Self, String> {
        c.validate()?;
        let rules = Self {
            motor: c.fahrzeuge.motor.clone(),
            turbo: c.fahrzeuge.turbo.clone(),
            tank: c.fahrzeuge.tank.clone(),
        };
        // Profile safety only; the E113 exact prices/rank effects are unchanged.
        for p in Part::ALL {
            for level in 0..=3 {
                rules.factor(p, level)?;
            }
        }
        Ok(rules)
    }
    fn curve(&self, p: Part) -> &PurchaseCurve {
        match p {
            Part::Motor => &self.motor,
            Part::Turbo => &self.turbo,
            Part::Tank => &self.tank,
        }
    }
    fn factor(&self, p: Part, rank: u8) -> Result<f64, String> {
        self.curve(p)
            .effect(rank)
            .filter(|v| v.is_finite() && (1. ..=MAX_COMPONENT_FACTOR).contains(v))
            .ok_or_else(|| {
                format!("E132 {p:?} effect outside supported fictional component bounds")
            })
    }
    fn effects(&self, r: PartRanks) -> Result<Factors, String> {
        if !r.valid() {
            return Err("E132 invalid stored ranks".into());
        }
        let motor = self.factor(Part::Motor, r.motor)?;
        let turbo = self.factor(Part::Turbo, r.turbo)?;
        let tank = self.factor(Part::Tank, r.tank)?;
        let drive = motor * turbo;
        if !drive.is_finite() || drive > MAX_DRIVE_FACTOR {
            return Err("E132 combined drive effect outside supported bounds".into());
        }
        Ok(Factors {
            motor,
            turbo,
            tank,
            drive,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Factors {
    pub motor: f64,
    pub turbo: f64,
    pub tank: f64,
    pub drive: f64,
}
impl Default for Factors {
    fn default() -> Self {
        Self {
            motor: 1.,
            turbo: 1.,
            tank: 1.,
            drive: 1.,
        }
    }
}

/// Actual storage and work efficiency from the existing E128 research state.
/// The host adapter supplies both once, never scales the same value again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MachineFactors {
    pub storage: f64,
    pub work_efficiency: f64,
}
impl Default for MachineFactors {
    fn default() -> Self {
        Self {
            storage: 1.,
            work_efficiency: 1.,
        }
    }
}
impl MachineFactors {
    fn valid(self) -> bool {
        [self.storage, self.work_efficiency]
            .into_iter()
            .all(|x| x.is_finite() && (1. ..=MAX_COMPONENT_FACTOR).contains(&x))
    }
}

/// E129/Purchase adapter derives this from the actual installed garage stage,
/// registered service bay and its obstruction check on the host. This type
/// is deliberately NOT serializable and is not included in the client request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GarageReadiness {
    GarageLocked,
    NotInBay,
    OccupiedOrUnsafe,
    Ready { vehicle: VehicleId },
}

/// Compatibility with the *existing game model*, not claims about real cars.
/// Only the two actual gearbox/Firing Order road families have turbo paths.
/// Storage is work-gas or work-battery; the two transport-only vehicles do
/// not magically acquire fuel consumption or unlimited range meters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageKind {
    GasLiters,
    BatteryKwh,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcousticKind {
    RoadFiringOrder,
    Propeller,
    Hover,
    ElectricShip,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compatibility {
    pub motor: bool,
    pub turbo: bool,
    pub storage: Option<StorageKind>,
    pub acoustic: AcousticKind,
}
impl Compatibility {
    pub fn supports(self, p: Part) -> bool {
        match p {
            Part::Motor => self.motor,
            Part::Turbo => self.turbo,
            Part::Tank => self.storage.is_some(),
        }
    }
}
pub fn compatibility(kind: VehicleKind, settings: &VehicleSettings) -> Compatibility {
    let (turbo, acoustic) = match kind {
        VehicleKind::GKlasse | VehicleKind::Unimog => (true, AcousticKind::RoadFiringOrder),
        VehicleKind::Cessna => (false, AcousticKind::Propeller),
        VehicleKind::Hovercraft => (false, AcousticKind::Hover),
        VehicleKind::Raumschiff => (false, AcousticKind::ElectricShip),
    };
    let storage = match kind {
        VehicleKind::Unimog | VehicleKind::Hovercraft
            if settings.tank_l.is_some() && settings.gas_l_pro_s.is_some() =>
        {
            Some(StorageKind::GasLiters)
        }
        VehicleKind::Raumschiff
            if settings.akku_kwh.is_some() && settings.verbrauch_kw.is_some() =>
        {
            Some(StorageKind::BatteryKwh)
        }
        _ => None,
    };
    Compatibility {
        motor: true,
        turbo,
        storage,
        acoustic,
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StoragePreview {
    pub kind: StorageKind,
    pub capacity: f64,
    pub remaining: f64,
    /// Existing continuously active work demand: liters/s or kWh/s.
    /// Not road driving consumption. Transport-only vehicles have no store.
    pub work_per_second: f64,
    pub remaining_work_seconds: f64,
    pub full_work_seconds: f64,
    /// Theoretical maximum operating distance at the displayed normal work
    /// movement cap, not a measured route or guarantee of ice output.
    pub remaining_work_distance_m: f64,
    pub full_work_distance_m: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadPreview {
    pub torque_rpm: [f64; 4],
    pub torque_curve_game: [f64; 4],
    pub gears: [f64; 6],
    pub axle_ratio: f64,
    pub idle_rpm: f64,
    pub max_rpm: f64,
    pub shift_pause_s: f64,
    pub reference_speed_m_s: f64,
}
/// Exact current/proposed derived settings. Road base ratio and acoustic bank
/// never get replaced by guessed engine audio; the same new effective cap and
/// scaled torque curve feed the existing E85 gear solver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preview {
    pub kind: VehicleKind,
    pub ranks: PartRanks,
    pub effects: Factors,
    pub compatibility: Compatibility,
    pub existing_tempo_rank: u8,
    pub existing_width_rank: u8,
    pub max_speed_m_s: f64,
    pub special_flight_speed_m_s: Option<f64>,
    pub width_m: f64,
    pub storage: Option<StoragePreview>,
    pub road: Option<RoadPreview>,
}
impl Preview {
    /// Use the original frozen road settings at every tick, NOT settings that
    /// were previously scaled. Existing gear/shift/RPM constraints are kept.
    pub fn road_settings(&self, base: &RoadSettings) -> Option<RoadSettings> {
        let preview = self.road?;
        let mut result = base.clone();
        result.drehmoment_nm = preview.torque_curve_game;
        Some(result)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FiringOrderInput {
    pub rpm: f32,
    pub load: f32,
    pub gear: i8,
    pub target_gear: i8,
    pub shift_seq: u32,
    pub shift_remaining_s: f32,
}
/// E86 already mixes its actual Firing Order sample bands from RPM/load.
/// Pass through actual E85 telemetry exactly; no speed-based RPM estimates,
/// no changed pitch based just on installed parts, no synthetic road sound.
pub fn firing_order_input(
    kind: VehicleKind,
    telemetry: Option<&RoadTelemetry>,
) -> Option<FiringOrderInput> {
    if !matches!(kind, VehicleKind::GKlasse | VehicleKind::Unimog) {
        return None;
    }
    let t = telemetry?;
    if !t.rpm.is_finite()
        || t.rpm < 0.
        || !t.load.is_finite()
        || !(0. ..=1.).contains(&t.load)
        || !t.shift_remaining_s.is_finite()
        || t.shift_remaining_s < 0.
    {
        return None;
    }
    Some(FiringOrderInput {
        rpm: t.rpm,
        load: if t.shifting() { 0. } else { t.load },
        gear: t.gear,
        target_gear: t.target_gear,
        shift_seq: t.shift_seq,
        shift_remaining_s: t.shift_remaining_s,
    })
}
pub(crate) fn finite_scaled(base: f64, factor: f64) -> Result<f64, String> {
    if factor == 1. && base.is_finite() && base >= 0. {
        return Ok(base);
    }
    let v = base * factor;
    if base.is_finite()
        && base >= 0.
        && factor.is_finite()
        && factor > 0.
        && v.is_finite()
        && v >= 0.
    {
        Ok(v)
    } else {
        Err("E132 invalid effective vehicle setting".into())
    }
}
fn make_preview(
    vehicle: &Vehicle,
    values: &Balancing,
    ranks: PartRanks,
    fx: Factors,
    research: MachineFactors,
) -> Result<Preview, String> {
    if !research.valid()
        || vehicle.tempo_stufe > 3
        || vehicle.breite_stufe > 3
        || !vehicle.energy.is_finite()
        || vehicle.energy < 0.
    {
        return Err("E132 invalid frozen vehicle/research or store state".into());
    }
    let base = values
        .fahrzeuge
        .get(vehicle.kind.key())
        .ok_or("E132 vehicle settings missing")?;
    let compatibility = compatibility(vehicle.kind, base);
    if Part::ALL
        .into_iter()
        .any(|p| ranks.rank(p) > 0 && !compatibility.supports(p))
    {
        return Err("E132 installed part incompatible with vehicle".into());
    }
    let max_speed_m_s = finite_scaled(base.tempo_m_pro_s[vehicle.tempo_stufe as usize], fx.drive)?;
    let special_flight_speed_m_s = base
        .flugtempo_m_pro_s
        .map(|v| finite_scaled(v, fx.drive))
        .transpose()?;
    let width_m = finite_scaled(base.breite_m[vehicle.breite_stufe as usize], 1.)?;
    let storage = if let Some(kind) = compatibility.storage {
        let (cap, work_rate) = match kind {
            StorageKind::GasLiters => (base.tank_l.unwrap(), base.gas_l_pro_s.unwrap()),
            StorageKind::BatteryKwh => (base.akku_kwh.unwrap(), base.verbrauch_kw.unwrap() / 3600.),
        };
        let factor = fx.tank * research.storage;
        if factor > MAX_COMPOSED_STORE_FACTOR {
            return Err("E132 combined store factor outside bounds".into());
        }
        let capacity = finite_scaled(cap, factor)?;
        let work_per_second = finite_scaled(work_rate, 1. / research.work_efficiency)?;
        if capacity <= 0. || work_per_second <= 0. {
            return Err("E132 invalid storage configuration".into());
        }
        // Preserve the actual absolute amount. Enlarging capacity creates
        // empty space; an upgrade never calls fill(), clamp() or Ledger earn.
        if vehicle.energy > capacity + capacity.max(1.) * 1e-10 {
            return Err("E132 absolute energy exceeds installed capacity".into());
        }
        let remaining_work_seconds = finite_scaled(vehicle.energy, 1. / work_per_second)?;
        let full_work_seconds = finite_scaled(capacity, 1. / work_per_second)?;
        Some(StoragePreview {
            kind,
            capacity,
            remaining: vehicle.energy,
            work_per_second,
            remaining_work_seconds,
            full_work_seconds,
            remaining_work_distance_m: finite_scaled(remaining_work_seconds, max_speed_m_s)?,
            full_work_distance_m: finite_scaled(full_work_seconds, max_speed_m_s)?,
        })
    } else {
        if vehicle.energy != 0. {
            return Err("E132 transport-only vehicle has nonzero unrepresented energy".into());
        }
        None
    };
    let road = if compatibility.acoustic == AcousticKind::RoadFiringOrder {
        let p = values
            .strassenantrieb
            .get(vehicle.kind.key())
            .ok_or("E132 road settings missing")?;
        let mut torque = p.drehmoment_nm;
        for v in &mut torque {
            *v = finite_scaled(*v, fx.drive)?;
        }
        Some(RoadPreview {
            torque_rpm: p.drehmoment_rpm,
            torque_curve_game: torque,
            gears: p.gaenge,
            axle_ratio: p.achse,
            idle_rpm: p.leerlauf_rpm,
            max_rpm: p.max_rpm,
            shift_pause_s: p.schaltpause_s,
            reference_speed_m_s: p.referenztempo_m_pro_s,
        })
    } else {
        None
    };
    Ok(Preview {
        kind: vehicle.kind,
        ranks,
        effects: fx,
        compatibility,
        existing_tempo_rank: vehicle.tempo_stufe,
        existing_width_rank: vehicle.breite_stufe,
        max_speed_m_s,
        special_flight_speed_m_s,
        width_m,
        storage,
        road,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub vehicle: VehicleId,
    pub part: Part,
    pub rank: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PurchaseRequest {
    pub order: OrderId,
    pub target: Target,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Ready,
    Purchased,
    AlreadyOwned,
    PreviousRank,
    InvalidRank,
    UnknownVehicle,
    Incompatible,
    GarageLocked,
    NotInBay,
    Unsafe,
    InvalidState,
    InvalidPrice,
    InsufficientFunds,
    DuplicateOrder,
    Unauthorized,
    CapacityLimit,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Quote {
    pub target: Target,
    pub status: Status,
    pub price: Option<f64>,
    pub current_rank: u8,
    pub current: Option<Preview>,
    pub proposed: Option<Preview>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Receipt {
    pub request: PurchaseRequest,
    pub status: Status,
    pub charged: f64,
    pub rank: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    vehicle: VehicleId,
    kind: VehicleKind,
    ranks: PartRanks,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PowertrainSnapshot {
    version: u16,
    profile_id: String,
    rules: Rules,
    #[serde(deserialize_with = "bounded_entries")]
    entries: Vec<Entry>,
}
fn bounded_entries<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Entry>, D::Error> {
    use serde::de::{Error, SeqAccess, Visitor};
    struct Entries;
    impl<'de> Visitor<'de> for Entries {
        type Value = Vec<Entry>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("bounded sorted vehicle component entries")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            if seq.size_hint().is_some_and(|n| n > MAX_ROWS) {
                return Err(A::Error::custom("E132 too many vehicle component entries"));
            }
            let mut rows = Vec::new();
            while let Some(row) = seq.next_element()? {
                if rows.len() >= MAX_ROWS {
                    return Err(A::Error::custom("E132 too many vehicle component entries"));
                }
                rows.push(row);
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(Entries)
}
#[derive(Resource, Clone, Debug)]
pub struct PowertrainState {
    profile_id: String,
    rules: Rules,
    entries: BTreeMap<VehicleId, Entry>,
}
impl PowertrainState {
    pub(crate) fn is_empty(&self) -> bool { self.entries.is_empty() }
    pub fn from_frozen(settings: &CampaignSettings) -> Result<Self, String> {
        Ok(Self {
            profile_id: settings.profil_id.clone(),
            rules: Rules::from_campaign(settings)?,
            entries: BTreeMap::new(),
        })
    }
    pub fn matches_frozen(&self, settings: &CampaignSettings) -> bool {
        self.profile_id == settings.profil_id
            && Rules::from_campaign(settings).is_ok_and(|r| r == self.rules)
    }
    pub fn ranks(&self, id: VehicleId) -> PartRanks {
        self.entries
            .get(&id)
            .map_or(PartRanks::default(), |r| r.ranks)
    }
    fn valid_ranks(&self, vehicle: &Vehicle) -> Result<PartRanks, String> {
        if let Some(e) = self.entries.get(&vehicle.id) {
            if e.kind != vehicle.kind {
                return Err("E132 ID bound to another vehicle kind".into());
            }
            Ok(e.ranks)
        } else {
            Ok(PartRanks::default())
        }
    }
    /// One checked movement multiplier from frozen component ranks. The real
    /// simulation's existing Tempo rank and road settings remain the base.
    pub fn drive_factor(&self, vehicle: &Vehicle) -> Result<f64, String> {
        Ok(self.factors(vehicle)?.drive)
    }
    pub fn factors(&self, vehicle: &Vehicle) -> Result<Factors, String> {
        self.rules.effects(self.valid_ranks(vehicle)?)
    }
    pub fn preview(
        &self,
        vehicle: &Vehicle,
        values: &Balancing,
        research: MachineFactors,
    ) -> Result<Preview, String> {
        let ranks = self.valid_ranks(vehicle)?;
        make_preview(vehicle, values, ranks, self.rules.effects(ranks)?, research)
    }
    /// Host and remote use this same pure preview for exact price/capacity and
    /// a target-rank comparison, never a speculative wallet/vehicle mutation.
    pub fn quote(
        &self,
        target: Target,
        garage: GarageReadiness,
        fleet: &Fleet,
        ledger: &Ledger,
        values: &Balancing,
        research: MachineFactors,
    ) -> Quote {
        let mut q = Quote {
            target,
            status: Status::InvalidRank,
            price: None,
            current_rank: self.ranks(target.vehicle).rank(target.part),
            current: None,
            proposed: None,
        };
        if !(1..=3).contains(&target.rank) {
            return q;
        }
        q.price = self.rules.curve(target.part).upgrade_price(target.rank - 1);
        let Some(v) = fleet
            .all
            .get(&target.vehicle)
            .filter(|v| v.id == target.vehicle)
        else {
            q.status = Status::UnknownVehicle;
            return q;
        };
        let Ok(current) = self.preview(v, values, research) else {
            q.status = Status::InvalidState;
            return q;
        };
        q.current = Some(current);
        if !current.compatibility.supports(target.part) {
            q.status = Status::Incompatible;
            q.price = None;
            return q;
        }
        if target.rank <= q.current_rank {
            q.status = Status::AlreadyOwned;
            q.price = None;
            return q;
        }
        let mut ranks = current.ranks;
        ranks.set(target.part, target.rank);
        q.proposed = self
            .rules
            .effects(ranks)
            .and_then(|fx| make_preview(v, values, ranks, fx, research))
            .ok();
        if q.proposed.is_none() {
            q.status = Status::InvalidState;
            return q;
        }
        if target.rank != q.current_rank + 1 {
            q.status = Status::PreviousRank;
            return q;
        }
        q.status = match garage {
            GarageReadiness::GarageLocked => Status::GarageLocked,
            GarageReadiness::NotInBay => Status::NotInBay,
            GarageReadiness::OccupiedOrUnsafe => Status::Unsafe,
            GarageReadiness::Ready { vehicle } if vehicle != target.vehicle => Status::NotInBay,
            GarageReadiness::Ready { .. } if !parked(v) => Status::Unsafe,
            GarageReadiness::Ready { .. }
                if !self.entries.contains_key(&v.id) && self.entries.len() >= MAX_ROWS =>
            {
                Status::CapacityLimit
            }
            GarageReadiness::Ready { .. } => match q.price {
                Some(price) => match ledger.affordability(price) {
                    Ok(()) => Status::Ready,
                    Err(BuyError::NotEnoughMoney) => Status::InsufficientFunds,
                    _ => Status::InvalidPrice,
                },
                None => Status::InvalidPrice,
            },
        };
        q
    }
    /// Only actual host-authority invokes this with an authenticated OrderId
    /// and trusted garage geometry/stage. Fleet is immutable: no new currency,
    /// refill, vehicle reset, Seat loss or alteration of old E28 levels.
    pub fn purchase(
        &mut self,
        request: PurchaseRequest,
        role: Role,
        players: &Players,
        garage: GarageReadiness,
        fleet: &Fleet,
        ledger: &mut Ledger,
        values: &Balancing,
        research: MachineFactors,
    ) -> Receipt {
        let target = request.target;
        let mut receipt = Receipt {
            request,
            status: Status::Unauthorized,
            charged: 0.,
            rank: self.ranks(target.vehicle).rank(target.part),
        };
        if role == Role::Guest
            || request.order.seq == 0
            || !players
                .get(request.order.player)
                .is_some_and(|p| p.connected)
        {
            return receipt;
        }
        let q = self.quote(target, garage, fleet, ledger, values, research);
        receipt.status = q.status;
        if q.status != Status::Ready {
            return receipt;
        }
        let price = q.price.expect("ready typed quote");
        let next = q.proposed.expect("ready validated effect");
        // All fallible validations before the sole authoritative booking.
        if let Err(e) = ledger.buy(request.order, price) {
            receipt.status = match e {
                BuyError::Duplicate => Status::DuplicateOrder,
                BuyError::NotEnoughMoney => Status::InsufficientFunds,
                BuyError::InvalidPrice => Status::InvalidPrice,
            };
            return receipt;
        }
        self.entries.insert(
            target.vehicle,
            Entry {
                vehicle: target.vehicle,
                kind: next.kind,
                ranks: next.ranks,
            },
        );
        receipt.status = Status::Purchased;
        receipt.charged = price;
        receipt.rank = target.rank;
        receipt
    }
    pub fn snapshot(&self) -> PowertrainSnapshot {
        PowertrainSnapshot {
            version: VERSION,
            profile_id: self.profile_id.clone(),
            rules: self.rules.clone(),
            entries: self.entries.values().copied().collect(),
        }
    }
    pub fn restore(
        settings: &CampaignSettings,
        snapshot: PowertrainSnapshot,
        fleet: &Fleet,
        values: &Balancing,
        research: MachineFactors,
    ) -> Result<Self, String> {
        let mut state = Self::from_frozen(settings)?;
        if snapshot.version != VERSION
            || snapshot.profile_id != state.profile_id
            || snapshot.rules != state.rules
            || snapshot.entries.len() > MAX_ROWS
        {
            return Err("E132 invalid/frozen powertrain snapshot".into());
        }
        let mut previous = None;
        for e in snapshot.entries {
            if previous.is_some_and(|id| e.vehicle <= id) || e.ranks.empty() || !e.ranks.valid() {
                return Err("E132 duplicate, unordered or invalid stored part ranks".into());
            }
            let v = fleet
                .all
                .get(&e.vehicle)
                .filter(|v| v.kind == e.kind && v.id == e.vehicle)
                .ok_or("E132 unknown or mismatched saved fleet ID")?;
            make_preview(v, values, e.ranks, state.rules.effects(e.ranks)?, research)?;
            previous = Some(e.vehicle);
            state.entries.insert(e.vehicle, e);
        }
        Ok(state)
    }
    pub fn encode_snapshot(&self) -> Result<Vec<u8>, String> {
        let mut b = MAGIC.to_vec();
        b.extend(postcard::to_stdvec(&self.snapshot()).map_err(|e| format!("E132 snapshot: {e}"))?);
        if b.len() > MAX_SNAPSHOT_BYTES {
            return Err("E132 powertrain snapshot too large".into());
        }
        Ok(b)
    }
    pub fn decode_snapshot(
        settings: &CampaignSettings,
        bytes: &[u8],
        fleet: &Fleet,
        values: &Balancing,
        research: MachineFactors,
    ) -> Result<Self, String> {
        if bytes.len() > MAX_SNAPSHOT_BYTES || !bytes.starts_with(MAGIC) {
            return Err("E132 invalid snapshot magic/length".into());
        }
        let (snapshot, rest): (PowertrainSnapshot, &[u8]) =
            postcard::take_from_bytes(&bytes[4..]).map_err(|e| format!("E132 snapshot: {e}"))?;
        if !rest.is_empty() {
            return Err("E132 trailing snapshot data".into());
        }
        Self::restore(settings, snapshot, fleet, values, research)
    }
}
fn parked(v: &Vehicle) -> bool {
    v.speed.is_finite()
        && v.speed.abs() <= PARKED_SPEED_M_S
        && v.driver.is_none()
        && !v.flying
        && !v.working
        && v.intent.throttle == 0.
        && v.intent.steer == 0.
        && v.intent.climb == 0.
        && !v.intent.work
        && !v.intent.fly
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        session::types::{DriveIntent, PlayerId, PlayerPose},
        vehicles::fleet::Driver,
    };
    use bevy::math::DVec3;
    fn settings(compact: bool) -> CampaignSettings {
        CampaignSettings::parse_fragment(if compact {
            include_str!("../../assets/campaign-profiles/playtest_kompakt.toml")
        } else {
            include_str!("../../assets/campaign-profiles/standard.toml")
        })
        .unwrap()
    }
    fn values() -> Balancing {
        Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap()
    }
    fn fleet(v: &Balancing) -> Fleet {
        let mut f = Fleet::default();
        for (i, kind) in [
            VehicleKind::GKlasse,
            VehicleKind::Cessna,
            VehicleKind::Unimog,
            VehicleKind::Hovercraft,
            VehicleKind::Raumschiff,
        ]
        .into_iter()
        .enumerate()
        {
            let id = VehicleId(i as u32);
            let s = &v.fahrzeuge[kind.key()];
            let energy = s.tank_l.or(s.akku_kwh).unwrap_or(0.) * 0.37;
            f.all.insert(
                id,
                Vehicle {
                    id,
                    kind,
                    pos: DVec3::Y * 2000.,
                    last_pos: DVec3::Y * 2000.,
                    forward: DVec3::X,
                    speed: 0.,
                    tempo_stufe: 2,
                    breite_stufe: 1,
                    driver: None,
                    intent: DriveIntent::default(),
                    energy,
                    working: false,
                    flying: false,
                },
            );
        }
        f.next = 5;
        f
    }
    fn players() -> Players {
        let mut p = Players::default();
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            p.join(
                id,
                PlayerPose {
                    pos: DVec3::Y * 2000.,
                    look: DVec3::X,
                },
            );
        }
        p
    }
    fn target(vehicle: u32, part: Part, rank: u8) -> Target {
        Target {
            vehicle: VehicleId(vehicle),
            part,
            rank,
        }
    }
    fn order(player: PlayerId, seq: u32, target: Target) -> PurchaseRequest {
        PurchaseRequest {
            order: OrderId { player, seq },
            target,
        }
    }
    fn ready(t: Target) -> GarageReadiness {
        GarageReadiness::Ready { vehicle: t.vehicle }
    }
    #[test]
    fn e132_actual_host_ledger_absolute_ranks_empty_tank_and_duplicate_orders() {
        let values = values();
        let p = players();
        let mut f = fleet(&values);
        let original = f.all.clone();
        let research = MachineFactors {
            storage: 1.17,
            work_efficiency: 1.17,
        };
        let config = settings(true);
        let mut s = PowertrainState::from_frozen(&config).unwrap();
        let mut l = Ledger::default();
        l.money = 100_000.;
        let tank = target(2, Part::Tank, 1);
        let req = order(PlayerId::HOST, 1, tank);
        let start = l.money;
        let initial = s.preview(&f.all[&tank.vehicle], &values, research).unwrap();
        assert_eq!(
            s.quote(
                tank,
                GarageReadiness::GarageLocked,
                &f,
                &l,
                &values,
                research
            )
            .status,
            Status::GarageLocked
        );
        assert_eq!(
            s.quote(
                tank,
                GarageReadiness::Ready {
                    vehicle: VehicleId(0)
                },
                &f,
                &l,
                &values,
                research
            )
            .status,
            Status::NotInBay
        );
        assert_eq!(
            s.purchase(
                req,
                Role::Guest,
                &p,
                ready(tank),
                &f,
                &mut l,
                &values,
                research
            )
            .status,
            Status::Unauthorized
        );
        let mut disconnected = p.clone();
        disconnected.get_mut(PlayerId::HOST).unwrap().connected = false;
        assert_eq!(
            s.purchase(
                req,
                Role::Host,
                &disconnected,
                ready(tank),
                &f,
                &mut l,
                &values,
                research
            )
            .status,
            Status::Unauthorized
        );
        f.all.get_mut(&tank.vehicle).unwrap().driver = Some(Driver::Helper);
        assert_eq!(
            s.quote(tank, ready(tank), &f, &l, &values, research).status,
            Status::Unsafe
        );
        f.all.get_mut(&tank.vehicle).unwrap().driver = None;
        f.all.get_mut(&tank.vehicle).unwrap().speed = 1.;
        assert_eq!(
            s.quote(tank, ready(tank), &f, &l, &values, research).status,
            Status::Unsafe
        );
        f.all.get_mut(&tank.vehicle).unwrap().speed = 0.;
        let skip = target(2, Part::Tank, 2);
        assert_eq!(
            s.quote(skip, ready(skip), &f, &l, &values, research).status,
            Status::PreviousRank
        );
        let mut poor = Ledger::default();
        assert_eq!(
            s.purchase(
                req,
                Role::Host,
                &p,
                ready(tank),
                &f,
                &mut poor,
                &values,
                research
            )
            .status,
            Status::InsufficientFunds
        );
        let q = s.quote(tank, ready(tank), &f, &l, &values, research);
        assert_eq!(q.price, config.fahrzeuge.tank.upgrade_price(0));
        let receipt = s.purchase(
            req,
            Role::Host,
            &p,
            ready(tank),
            &f,
            &mut l,
            &values,
            research,
        );
        assert_eq!(receipt.status, Status::Purchased);
        assert_eq!(l.money, start - receipt.charged);
        let after = s.preview(&f.all[&tank.vehicle], &values, research).unwrap();
        assert_eq!(after, q.proposed.unwrap());
        let before_store = initial.storage.unwrap();
        let store = after.storage.unwrap();
        assert!(store.capacity > before_store.capacity);
        assert!(store.full_work_distance_m > before_store.full_work_distance_m);
        assert_eq!(store.remaining.to_bits(), before_store.remaining.to_bits());
        assert_eq!(
            store.remaining_work_seconds.to_bits(),
            before_store.remaining_work_seconds.to_bits()
        );
        assert_eq!(after.width_m, initial.width_m);
        assert_eq!(after.existing_tempo_rank, 2);
        assert_eq!(after.existing_width_rank, 1);
        let paid = l.money;
        assert_eq!(
            s.purchase(
                req,
                Role::Host,
                &p,
                ready(tank),
                &f,
                &mut l,
                &values,
                research
            )
            .status,
            Status::AlreadyOwned
        );
        // Same order may not buy another rank/part, even if it is available.
        let second = order(PlayerId::HOST, 1, target(2, Part::Motor, 1));
        assert_eq!(
            s.purchase(
                second,
                Role::Host,
                &p,
                ready(second.target),
                &f,
                &mut l,
                &values,
                research
            )
            .status,
            Status::DuplicateOrder
        );
        assert_eq!(l.buy(req.order, 1.), Err(BuyError::Duplicate));
        assert_eq!(l.money, paid);
        // Different connected player with same numerical sequence is distinct.
        let next = order(PlayerId::GUEST, 1, target(2, Part::Motor, 1));
        let receipt = s.purchase(
            next,
            Role::Host,
            &p,
            ready(next.target),
            &f,
            &mut l,
            &values,
            research,
        );
        assert_eq!(receipt.status, Status::Purchased);
        assert_eq!(
            s.ranks(tank.vehicle),
            PartRanks {
                motor: 1,
                turbo: 0,
                tank: 1
            }
        );
        assert_eq!(
            f.all, original,
            "no absolute energy, E28 rank, seat or model mutation"
        );
        let bytes = s.encode_snapshot().unwrap();
        let restored =
            PowertrainState::decode_snapshot(&config, &bytes, &f, &values, research).unwrap();
        assert_eq!(restored.snapshot(), s.snapshot());
        assert_eq!(restored.encode_snapshot().unwrap(), bytes);
        let mut reloaded_ledger = l.clone();
        let again = order(PlayerId::HOST, 8, tank);
        let mut restored = restored;
        assert_eq!(
            restored
                .purchase(
                    again,
                    Role::Host,
                    &p,
                    ready(tank),
                    &f,
                    &mut reloaded_ledger,
                    &values,
                    research
                )
                .status,
            Status::AlreadyOwned
        );
        assert_eq!(reloaded_ledger.money, l.money);
    }
    #[test]
    fn e132_all_five_real_vehicle_families_exact_profiles_compatibility_and_storage() {
        let values = values();
        let f = fleet(&values);
        let players = players();
        for compact in [false, true] {
            let config = settings(compact);
            let mut state = PowertrainState::from_frozen(&config).unwrap();
            let mut ledger = Ledger::default();
            ledger.money = 1_000_000.;
            let research = MachineFactors::default();
            let mut seq = 1;
            for id in f.all.keys().copied() {
                let v = &f.all[&id];
                let before = state.preview(v, &values, research).unwrap();
                assert_eq!(before.max_speed_m_s, v.max_speed(&values));
                assert_eq!(before.width_m, v.width_m(&values));
                assert_eq!(
                    before.compatibility.turbo,
                    matches!(v.kind, VehicleKind::GKlasse | VehicleKind::Unimog)
                );
                assert_eq!(
                    before.storage.map(|s| s.capacity),
                    v.settings(&values).tank_l.or(v.settings(&values).akku_kwh)
                );
                for part in Part::ALL {
                    let t = Target {
                        vehicle: id,
                        part,
                        rank: 1,
                    };
                    let q = state.quote(t, ready(t), &f, &ledger, &values, research);
                    if !before.compatibility.supports(part) {
                        assert_eq!(q.status, Status::Incompatible);
                        assert_eq!(q.price, None);
                        continue;
                    }
                    assert_eq!(
                        q.price,
                        match part {
                            Part::Motor => config.fahrzeuge.motor.upgrade_price(0),
                            Part::Turbo => config.fahrzeuge.turbo.upgrade_price(0),
                            Part::Tank => config.fahrzeuge.tank.upgrade_price(0),
                        }
                    );
                    assert_eq!(q.status, Status::Ready);
                    let receipt = state.purchase(
                        order(PlayerId::HOST, seq, t),
                        Role::Host,
                        &players,
                        ready(t),
                        &f,
                        &mut ledger,
                        &values,
                        research,
                    );
                    seq += 1;
                    assert_eq!(receipt.status, Status::Purchased);
                    assert_eq!(receipt.charged, q.price.unwrap());
                }
                let a = state.preview(v, &values, research).unwrap();
                assert!(a.max_speed_m_s > before.max_speed_m_s);
                assert_eq!(a.width_m, before.width_m);
                assert_eq!(
                    a.storage.map(|s| s.remaining),
                    before.storage.map(|s| s.remaining)
                );
                match v.kind {
                    VehicleKind::GKlasse | VehicleKind::Cessna => assert!(a.storage.is_none()),
                    VehicleKind::Unimog | VehicleKind::Hovercraft => {
                        assert_eq!(a.storage.unwrap().kind, StorageKind::GasLiters)
                    }
                    VehicleKind::Raumschiff => {
                        assert_eq!(a.storage.unwrap().kind, StorageKind::BatteryKwh);
                        assert!(
                            a.special_flight_speed_m_s.unwrap()
                                > before.special_flight_speed_m_s.unwrap()
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn e132_same_frozen_world_two_parts_measured_existing_gear_solver_and_firing_order() {
        let values = values();
        let config = settings(true);
        let fleet = fleet(&values);
        let p = players();
        let research = MachineFactors::default();
        // Freeze the same actual game world profile independently; this is a
        // paired CPU drive witness, not a promised real-world vehicle speed.
        let (_, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let strata = strata.unwrap();
        let seed = crate::balancing::strata::WorldSeed(77);
        let scene = strata.freeze(seed, &values.welt).unwrap();
        assert_eq!(scene, strata.freeze(seed, &values.welt).unwrap());
        let v = &fleet.all[&VehicleId(0)];
        let base = &values.strassenantrieb[v.kind.key()];
        let mut state = PowertrainState::from_frozen(&config).unwrap();
        let before = state.preview(v, &values, research).unwrap();
        let mut ledger = Ledger::default();
        ledger.money = 10_000.;
        for (i, part) in [Part::Motor, Part::Turbo].into_iter().enumerate() {
            let t = target(0, part, 1);
            assert_eq!(
                state
                    .purchase(
                        order(PlayerId::HOST, i as u32 + 1, t),
                        Role::Host,
                        &p,
                        ready(t),
                        &fleet,
                        &mut ledger,
                        &values,
                        research
                    )
                    .status,
                Status::Purchased
            );
        }
        let after = state.preview(v, &values, research).unwrap();
        assert_eq!(
            after.effects.drive,
            config.fahrzeuge.motor.effect(1).unwrap() * config.fahrzeuge.turbo.effect(1).unwrap()
        );
        assert_eq!(after.road.unwrap().gears, base.gaenge);
        assert_eq!(after.road.unwrap().axle_ratio, base.achse);
        let simulate = |preview: Preview, helper: bool| {
            let road = preview.road_settings(base).unwrap();
            let mut telemetry = RoadTelemetry::default();
            let mut speed = 0.;
            let mut distance = 0.;
            for _ in 0..1800 {
                let (next, delta) = telemetry.advance(
                    speed,
                    1.,
                    helper,
                    true,
                    preview.max_speed_m_s,
                    &road,
                    values.bewegung.schwerkraft_m_pro_s2,
                    1. / crate::session::TICK_HZ,
                );
                speed = next;
                distance += delta;
            }
            (speed, distance, telemetry)
        };
        let first = simulate(before, false);
        let second = simulate(after, false);
        let repeat = simulate(after, false);
        assert!(second.0 > first.0 && second.1 > first.1);
        assert_eq!(second, repeat);
        let helper = simulate(after, true);
        let helper_repeat = simulate(after, true);
        assert_eq!(helper, helper_repeat);
        let actual = firing_order_input(v.kind, Some(&second.2)).unwrap();
        assert_eq!(actual.rpm, second.2.rpm);
        assert_eq!(actual.load, second.2.load);
        assert_eq!(actual.shift_seq, second.2.shift_seq);
        assert!(firing_order_input(VehicleKind::Cessna, Some(&second.2)).is_none());
        assert!(firing_order_input(v.kind, None).is_none());
        eprintln!(
            "E132 same seed 77 / 60 simulated seconds: cap {:.2}->{:.2}, measured {:.2}->{:.2} m/s; actual E85 rpm {:.0} load {:.3}",
            before.max_speed_m_s, after.max_speed_m_s, first.0, second.0, actual.rpm, actual.load
        );
    }
    #[test]
    fn e132_actual_drive_storage_and_instrument_consumers_use_confirmed_ranks_once(){
        use crate::vehicles::{drive::drive_road_upgraded,gearbox::RoadGearboxes,flame::supply_need,cockpit::CockpitSample};
        let values=values();let config=settings(true);let fleet=fleet(&values);let players=players();
        let mut state=PowertrainState::from_frozen(&config).unwrap();
        let mut ledger=Ledger::default();ledger.money=100_000.;
        let mut stock=fleet.all[&VehicleId(0)].clone();stock.driver=Some(crate::vehicles::fleet::Driver::Player(PlayerId::HOST));stock.intent.throttle=1.;
        let mut a=stock.clone();let mut b=stock.clone();let mut ga=RoadGearboxes::default();let mut gb=RoadGearboxes::default();
        for _ in 0..120{
            drive_road_upgraded(&mut a,2000.,&values,&mut ga,None,1./crate::session::TICK_HZ).unwrap();
            drive_road_upgraded(&mut b,2000.,&values,&mut gb,Some(&state),1./crate::session::TICK_HZ).unwrap();
        }
        assert_eq!(a,b);assert_eq!(ga,gb);
        for (i,t) in [target(0,Part::Motor,1),target(0,Part::Turbo,1),target(2,Part::Tank,1),target(4,Part::Tank,1)].into_iter().enumerate(){
            assert_eq!(state.purchase(order(PlayerId::HOST,10+i as u32,t),Role::Host,&players,ready(t),&fleet,&mut ledger,&values,MachineFactors::default()).status,Status::Purchased);
        }
        let mut base=stock.clone();let mut tuned=stock;let mut base_gears=RoadGearboxes::default();let mut tuned_gears=RoadGearboxes::default();
        for _ in 0..1800{
            drive_road_upgraded(&mut base,2000.,&values,&mut base_gears,None,1./crate::session::TICK_HZ).unwrap();
            drive_road_upgraded(&mut tuned,2000.,&values,&mut tuned_gears,Some(&state),1./crate::session::TICK_HZ).unwrap();
        }
        assert!(tuned.speed>base.speed);assert_eq!(tuned_gears.get(tuned.id).unwrap().speed_m_s,tuned.speed as f32);
        let sample=CockpitSample::from_vehicle_upgraded(&tuned,&values,&tuned_gears,None,None,Some(&state)).unwrap();
        assert_eq!(sample.mode_speed_cap_m_s,tuned.max_speed_upgraded(&values,Some(&state)).unwrap());
        for id in [VehicleId(2),VehicleId(4)]{
            let v=&fleet.all[&id];let before=v.energy;
            let (_,base,wanted)=supply_need(v,&values,1.,0.,None,None).unwrap();
            let (_,after,new_wanted)=supply_need(v,&values,1.,0.,None,Some(&state)).unwrap();
            let preview=state.preview(v,&values,MachineFactors::default()).unwrap().storage.unwrap();
            assert!(after>base&&new_wanted>wanted);
            assert_eq!(after,preview.capacity);assert_eq!(new_wanted,after-before);assert_eq!(v.energy,before);
            let sample=CockpitSample::from_vehicle_upgraded(v,&values,&RoadGearboxes::default(),None,Some(2000.),Some(&state)).unwrap();
            assert_eq!(sample.energy.unwrap().capacity,after);
        }
    }
    #[test]
    fn e132_rejects_malformed_snapshot_frozen_rules_invalid_power_and_wrong_kind() {
        let values = values();
        let f = fleet(&values);
        let config = settings(true);
        let mut state = PowertrainState::from_frozen(&config).unwrap();
        let mut l = Ledger::default();
        l.money = 10_000.;
        let p = players();
        let r = MachineFactors::default();
        let t = target(2, Part::Tank, 1);
        assert_eq!(
            state
                .purchase(
                    order(PlayerId::HOST, 1, t),
                    Role::Host,
                    &p,
                    ready(t),
                    &f,
                    &mut l,
                    &values,
                    r
                )
                .status,
            Status::Purchased
        );
        let good = state.snapshot();
        let bytes = state.encode_snapshot().unwrap();
        for n in 0..bytes.len() {
            assert!(
                PowertrainState::decode_snapshot(&config, &bytes[..n], &f, &values, r).is_err()
            );
        }
        let mut bad = bytes.clone();
        bad.push(0);
        assert!(PowertrainState::decode_snapshot(&config, &bad, &f, &values, r).is_err());
        assert!(
            PowertrainState::decode_snapshot(&settings(false), &bytes, &f, &values, r).is_err()
        );
        let mut bad = good.clone();
        bad.entries.push(bad.entries[0]);
        assert!(PowertrainState::restore(&config, bad, &f, &values, r).is_err());
        let mut bad = good.clone();
        bad.entries[0].kind = VehicleKind::GKlasse;
        assert!(PowertrainState::restore(&config, bad, &f, &values, r).is_err());
        let mut bad = good.clone();
        bad.entries[0].ranks.tank = 4;
        assert!(PowertrainState::restore(&config, bad, &f, &values, r).is_err());
        let mut bad = good.clone();
        bad.entries[0].vehicle = VehicleId(42);
        assert!(PowertrainState::restore(&config, bad, &f, &values, r).is_err());
        assert!(
            state
                .preview(
                    &f.all[&VehicleId(2)],
                    &values,
                    MachineFactors {
                        storage: f64::NAN,
                        work_efficiency: 1.
                    }
                )
                .is_err()
        );
        let mut excessive = config.clone();
        excessive.fahrzeuge.motor.wirkungsfaktoren[3] = 9.;
        assert!(PowertrainState::from_frozen(&excessive).is_err());
    }
}
