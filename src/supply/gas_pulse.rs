//! E204 - fictional game resource accounting only. No real gas, device,
//! ignition or destructive behavior. The old GasNetwork has only per-tick
//! throughput, not a stored field reserve; a new explicit finite mode owns
//! one canonical reserve shared by actual tank requests and future approved
//! environmental actions. No retroactive stock or duplicate source.
use super::gas::{GasField, GasFlow, GasNetwork};
use super::placement::Buildings;
use crate::{
    balancing::Balancing,
    planet::{grid::PlanetGrid, volume_round::VolumeRound},
    save::depth::{BoundedVec, checksum},
    session::{
        Players, Role,
        mode::{ModeRecord, Transition, WorldId, WorldMode},
        types::{BuildKind, BuildingId, GasFieldId, HexId, PlayerId},
    },
};
use bevy::math::DVec3;
use serde::{
    Deserialize, Serialize,
    de::{self, SeqAccess, Visitor},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

// Accounting precision in this fictional game's existing displayed litres.
const UNITS_PER_L: u64 = 1_000_000;
const MAX_STOCK_UNITS: u64 = 1_000_000_000_000;
const MAX_FIELDS: usize = 4096;
const MAX_BYTES: usize = 512 << 10;
const MAGIC: &[u8; 4] = b"GR01";
pub const RESERVE_KEY: &str = "__e204_gas_reserve_v1";
const PREFIX: &str = "__e204_gas_reserve_";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GasReservePolicy {
    /// Explicit new-world opt-in, never a migration/default for old worlds.
    pub enabled: bool,
    pub initial_game_l: u64,
    pub action_cost_game_l: u64,
    /// Abstract local game visual preview only, not a physical model.
    pub preview_radius_m: f64,
    pub confirmation_distance_m: f64,
    pub cooldown_ticks: u64,
}
impl GasReservePolicy {
    pub fn from_canonical_toml(text: &str) -> Result<Option<Self>, String> {
        let t: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
        let Some(v) = t.get("finite_gas") else {
            return Ok(None);
        };
        let policy: Self = v
            .clone()
            .try_into()
            .map_err(|e: toml::de::Error| format!("finite_gas: {e}"))?;
        policy.validate()?;
        Ok(Some(policy))
    }
    pub fn validate(&self) -> Result<(), String> {
        let cap = self
            .initial_game_l
            .checked_mul(UNITS_PER_L)
            .filter(|v| *v > 0 && *v <= MAX_STOCK_UNITS)
            .ok_or("finite_gas.initial_game_l bounds")?;
        let cost = self
            .action_cost_game_l
            .checked_mul(UNITS_PER_L)
            .filter(|v| *v > 0 && *v <= cap)
            .ok_or("finite_gas.action_cost_game_l bounds")?;
        if cost > cap
            || !self.preview_radius_m.is_finite()
            || !(0.1..=8.).contains(&self.preview_radius_m)
            || !self.confirmation_distance_m.is_finite()
            || !(0.1..=16.).contains(&self.confirmation_distance_m)
            || self.cooldown_ticks == 0
            || self.cooldown_ticks > 1_000_000
        {
            return Err("finite_gas invalid bounded cosmetic preview/confirmation/cooldown".into());
        }
        Ok(())
    }
    fn initial(&self) -> u64 {
        self.initial_game_l * UNITS_PER_L
    }
    fn cost(&self) -> u64 {
        self.action_cost_game_l * UNITS_PER_L
    }
}
fn to_l(units: u64) -> f64 {
    units as f64 / UNITS_PER_L as f64
}
fn floor_units(l: f64) -> u64 {
    if !l.is_finite() || l <= 0. {
        return 0;
    }
    let mut u = (l * UNITS_PER_L as f64)
        .floor()
        .clamp(0., MAX_STOCK_UNITS as f64) as u64;
    // Never return a representable delivery larger than the requested budget.
    if u > 0 && to_l(u) > l {
        u -= 1;
    }
    u
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldReserve {
    id: GasFieldId,
    hex: HexId,
    direction: DVec3,
    initial: u64,
    remaining: u64,
    tank_spent: u64,
    action_spent: u64,
    last_action_tick: Option<u64>,
}
fn bounded_rows<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<FieldReserve>, D::Error> {
    struct Rows;
    impl<'de> Visitor<'de> for Rows {
        type Value = Vec<FieldReserve>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("bounded exact field reserve rows")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            if seq.size_hint().is_some_and(|n| n > MAX_FIELDS) {
                return Err(de::Error::custom("field reserve bound"));
            }
            let mut rows = Vec::new();
            while let Some(row) = seq.next_element()? {
                if rows.len() == MAX_FIELDS {
                    return Err(de::Error::custom("field reserve bound"));
                }
                rows.push(row);
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(Rows)
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FiniteGasReserve {
    version: u16,
    world: WorldId,
    profile_checksum: u64,
    policy: GasReservePolicy,
    revision: u64,
    #[serde(deserialize_with = "bounded_rows")]
    rows: Vec<FieldReserve>,
}
fn profile_checksum(world: &VolumeRound) -> Result<u64, String> {
    Ok(checksum(
        &postcard::to_stdvec(&world.profile).map_err(|e| e.to_string())?,
    ))
}
fn actual_field(fields: &[GasField], id: GasFieldId) -> Option<&GasField> {
    fields.get(id.0 as usize).filter(|f| f.id == id)
}
fn matches_field(row: &FieldReserve, field: &GasField) -> bool {
    row.id == field.id
        && row.hex == field.hex
        && field.pos.is_finite()
        && field.pos.length_squared() > 0.
        && row.direction.dot(field.pos.normalize()) >= 1. - 1e-10
}
impl FiniteGasReserve {
    /// Explicit fresh *non-achievement* mode only. Existing Campaign balance
    /// is deliberately not changed by this candidate. Production E204 still
    /// needs a coordinated actual E202 gas-source adapter for the action.
    pub(crate) fn fresh(
        role: Role,
        mode: &ModeRecord,
        world: &VolumeRound,
        grid: &PlanetGrid,
        fields: &[GasField],
        policy: GasReservePolicy,
    ) -> Result<Self, String> {
        policy.validate()?;
        if !policy.enabled
            || role == Role::Guest
            || mode.mode() != WorldMode::Freeplay
            || mode.prospectively_eligible()
            || mode.transition() != Transition::Fresh
            || world.simulation_tick != 0
            || world.accounting.last_seq().is_some()
        {
            return Err(
                "E204 finite reserve requires explicit fresh experimental freeplay authority"
                    .into(),
            );
        }
        if fields.is_empty() || fields.len() > MAX_FIELDS {
            return Err("E204 actual generated gas-field count outside bound".into());
        }
        let mut rows = Vec::with_capacity(fields.len());
        for (i, f) in fields.iter().enumerate() {
            let dir = f
                .pos
                .try_normalize()
                .filter(|d| d.is_finite())
                .ok_or("E204 invalid actual generated field direction")?;
            if f.id.0 as usize != i || grid.hex_at(dir) != f.hex {
                return Err("E204 actual field identity/hex mismatch".into());
            }
            rows.push(FieldReserve {
                id: f.id,
                hex: f.hex,
                direction: dir,
                initial: policy.initial(),
                remaining: policy.initial(),
                tank_spent: 0,
                action_spent: 0,
                last_action_tick: None,
            });
        }
        let result = Self {
            version: 1,
            world: mode.id(),
            profile_checksum: profile_checksum(world)?,
            policy,
            revision: 0,
            rows,
        };
        result.validate(mode, world, grid, fields)?;
        Ok(result)
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn policy(&self) -> &GasReservePolicy {
        &self.policy
    }
    pub fn world(&self) -> WorldId {
        self.world
    }
    pub fn remaining_game_l(&self, id: GasFieldId) -> Option<f64> {
        self.rows
            .get(id.0 as usize)
            .filter(|r| r.id == id)
            .map(|r| to_l(r.remaining))
    }
    pub(crate) fn available_tank_units(&self, field: &GasField, wanted: f64) -> u64 {
        self.rows
            .get(field.id.0 as usize)
            .filter(|r| field.revealed && matches_field(r, field))
            .map_or(0, |r| r.remaining.min(floor_units(wanted)))
    }
    pub(crate) fn available_tank_l(&self, field: &GasField, wanted: f64) -> f64 {
        to_l(self.available_tank_units(field, wanted))
    }
    pub(crate) fn tank_l(units: u64) -> f64 {
        to_l(units)
    }
    pub(crate) fn debit_tank_units(&mut self, field: &GasField, u: u64) -> Option<f64> {
        let r = self
            .rows
            .get_mut(field.id.0 as usize)
            .filter(|r| field.revealed && matches_field(r, field))?;
        if u == 0 || u > r.remaining {
            return None;
        }
        let rev = self.revision.checked_add(1)?;
        let tank = r.tank_spent.checked_add(u)?;
        r.remaining -= u;
        r.tank_spent = tank;
        self.revision = rev;
        Some(to_l(u))
    }
    pub(crate) fn validate(
        &self,
        mode: &ModeRecord,
        world: &VolumeRound,
        grid: &PlanetGrid,
        fields: &[GasField],
    ) -> Result<(), String> {
        self.policy.validate()?;
        if self.version != 1
            || !self.policy.enabled
            || mode.mode() != WorldMode::Freeplay
            || mode.prospectively_eligible()
            || self.world != mode.id()
            || self.profile_checksum != profile_checksum(world)?
            || self.rows.len() != fields.len()
            || self.rows.is_empty()
            || self.rows.len() > MAX_FIELDS
        {
            return Err("E204 reserve archive not the actual frozen experimental world".into());
        }
        let mut spent = 0u128;
        for (i, (r, f)) in self.rows.iter().zip(fields).enumerate() {
            if r.id.0 as usize != i
                || !matches_field(r, f)
                || grid.hex_at(r.direction) != r.hex
                || !r.direction.is_finite()
                || (r.direction.length_squared() - 1.).abs() > 1e-8
                || r.initial != self.policy.initial()
                || r.remaining
                    .checked_add(r.tank_spent)
                    .and_then(|v| v.checked_add(r.action_spent))
                    != Some(r.initial)
                || (r.action_spent > 0) != r.last_action_tick.is_some()
                || r.last_action_tick
                    .is_some_and(|t| t > world.simulation_tick)
                || r.action_spent % self.policy.cost() != 0
                || (!f.revealed && (r.tank_spent > 0 || r.action_spent > 0))
            {
                return Err("E204 invalid original field reserve/consumed stock".into());
            }
            spent += u128::from(r.tank_spent) + u128::from(r.action_spent);
        }
        if u128::from(self.revision) > spent || (spent == 0) != (self.revision == 0) {
            return Err("E204 reserve revision cannot match total consumption".into());
        }
        Ok(())
    }
    pub(crate) fn encode(&self) -> Result<Vec<u8>, String> {
        let mut result = MAGIC.to_vec();
        let payload = postcard::to_io(self, BoundedVec::new(MAX_BYTES - 4))
            .map_err(|e| e.to_string())?
            .into_inner();
        result.extend_from_slice(&payload);
        Ok(result)
    }
    pub(crate) fn decode(
        bytes: &[u8],
        mode: &ModeRecord,
        world: &VolumeRound,
        grid: &PlanetGrid,
        fields: &[GasField],
    ) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES || !bytes.starts_with(MAGIC) {
            return Err("E204 invalid bounded reserve archive".into());
        }
        let (this, tail): (Self, &[u8]) =
            postcard::take_from_bytes(&bytes[4..]).map_err(|e| e.to_string())?;
        if !tail.is_empty() {
            return Err("E204 trailing reserve state".into());
        }
        this.validate(mode, world, grid, fields)?;
        Ok(this)
    }
    pub(crate) fn extends(&self, prior: &Self) -> Result<(), String> {
        if self.world != prior.world
            || self.profile_checksum != prior.profile_checksum
            || self.policy != prior.policy
            || self.revision < prior.revision
            || (self.revision == prior.revision && self != prior)
            || self.rows.len() != prior.rows.len()
        {
            return Err("E204 dropped or reversed immutable reserve identity".into());
        }
        for (a, b) in self.rows.iter().zip(&prior.rows) {
            if a.id != b.id
                || a.hex != b.hex
                || a.direction != b.direction
                || a.initial != b.initial
                || a.remaining > b.remaining
                || a.tank_spent < b.tank_spent
                || a.action_spent < b.action_spent
                || a.last_action_tick < b.last_action_tick
            {
                return Err("E204 reserve successor gives stock back or rewrites source".into());
            }
        }
        Ok(())
    }
}

/// The exact old GasNetwork DTO still serializes fields + transient Delivered
/// as before. This independent optional bounded sidecar is the only reserve
/// persistence. Caller must install it with the actual staged gas/world/mode,
/// preserve monotonic prior on same-world rejoin, and include changed revision
/// even when existing consumers bypass GasNetwork ECS change detection.
pub(crate) fn append_reserve_blob(
    gas: &GasNetwork,
    blobs: &mut Vec<crate::session::types::StateBlob>,
) -> Result<Option<u64>, String> {
    if blobs.iter().any(|b| b.key.starts_with(PREFIX)) {
        return Err("E204 duplicate reserve sidecar".into());
    }
    let Some(state) = gas.finite_reserve() else {
        return Ok(None);
    };
    blobs.push(crate::session::types::StateBlob {
        key: RESERVE_KEY.into(),
        data: state.encode()?,
    });
    Ok(Some(state.revision()))
}
pub(crate) fn take_reserve_blob(
    blobs: &mut Vec<crate::session::types::StateBlob>,
) -> Result<Option<Vec<u8>>, String> {
    let indices = blobs
        .iter()
        .enumerate()
        .filter(|(_, b)| b.key.starts_with(PREFIX))
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    match indices.as_slice() {
        [] => Ok(None),
        [i] if blobs[*i].key == RESERVE_KEY && blobs[*i].data.len() <= MAX_BYTES => {
            Ok(Some(blobs.remove(*i).data))
        }
        _ => Err("E204 invalid reserve sidecar version/duplicate".into()),
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum PulseUnavailable {
    NoAuthority,
    NotRevealed,
    NotAtSource,
    NoFiniteReserve,
    InsufficientReserve,
    Cooldown,
    NoEnvironmentalSourceAdapter,
    StaleConfirmation,
}
#[derive(Clone, Debug, PartialEq)]
pub struct GasPulsePreview {
    pub actor: PlayerId,
    pub field: GasFieldId,
    pub center: DVec3,
    pub radius_m: Option<f64>,
    pub reserve_game_l: Option<f64>,
    pub cost_game_l: Option<f64>,
    pub connected_taps: usize,
    pub flowing_taps: usize,
    pub blocked: PulseUnavailable,
    epoch: u64,
    world: WorldId,
    reserve_revision: Option<u64>,
}
/// Only host/solo authoritative UI may quote a positively revealed existing
/// field and actual connected actor near it. An unexposed ID returns no
/// coordinates. Quote reads current shared supply/stock but never changes it.
pub fn preview(
    role: Role,
    epoch: u64,
    mode: &ModeRecord,
    world: &VolumeRound,
    grid: &PlanetGrid,
    players: &Players,
    gas: &GasNetwork,
    buildings: &Buildings,
    flow: &GasFlow,
    values: &Balancing,
    actor: PlayerId,
    field: GasFieldId,
) -> Result<GasPulsePreview, PulseUnavailable> {
    if role == Role::Guest
        || !matches!(actor, PlayerId::HOST | PlayerId::GUEST)
        || role == Role::Solo && actor != PlayerId::HOST
    {
        return Err(PulseUnavailable::NoAuthority);
    }
    let p = players
        .get(actor)
        .filter(|p| p.connected && p.vehicle.is_none() && p.pose.pos.is_finite())
        .ok_or(PulseUnavailable::NoAuthority)?;
    let f = actual_field(&gas.fields, field)
        .filter(|f| f.revealed && f.pos.is_finite() && f.pos.length_squared() > 0.)
        .ok_or(PulseUnavailable::NotRevealed)?;
    let direction = f.pos.normalize();
    if grid.hex_at(direction) != f.hex
        || world
            .sample(grid, direction)
            .map_or(true, |s| s.remaining_m > 0.)
    {
        return Err(PulseUnavailable::NotRevealed);
    }
    let reserve = gas.finite_reserve().filter(|r| r.world() == mode.id());
    let confirm_range = reserve.map_or(values.versorgung.baureichweite_m, |r| {
        r.policy.confirmation_distance_m
    });
    if !confirm_range.is_finite() || p.pose.pos.distance(f.pos) > confirm_range {
        return Err(PulseUnavailable::NotAtSource);
    }
    let taps = buildings
        .all
        .values()
        .filter(|b| {
            gas.source(buildings, b.id)
                .and_then(|root| buildings.all.get(&root))
                .is_some_and(
                    |source| matches!(source.kind,BuildKind::Gasanschluss{field:id} if id==field),
                )
        })
        .map(|b| b.id)
        .collect::<BTreeSet<BuildingId>>();
    let active = taps.iter().filter(|id| flow.0.contains(id)).count();
    let (row, policy) = reserve
        .and_then(|r| {
            r.rows
                .get(field.0 as usize)
                .filter(|row| matches_field(row, f))
                .map(|row| (row, &r.policy))
        })
        .unzip();
    let blocked = match (row, policy) {
        (None, _) | (_, None) => PulseUnavailable::NoFiniteReserve,
        (Some(row), Some(policy)) if row.remaining < policy.cost() => {
            PulseUnavailable::InsufficientReserve
        }
        (Some(row), Some(policy))
            if row.last_action_tick.is_some_and(|t| {
                world.simulation_tick.saturating_sub(t) < policy.cooldown_ticks
            }) =>
        {
            PulseUnavailable::Cooldown
        }
        // Existing E202 supports immutable authored geothermal/lava SourceId
        // only, not this gas field. No substitute source or spending allowed.
        _ => PulseUnavailable::NoEnvironmentalSourceAdapter,
    };
    Ok(GasPulsePreview {
        actor,
        field,
        center: f.pos,
        radius_m: policy.map(|p| p.preview_radius_m),
        reserve_game_l: row.map(|r| to_l(r.remaining)),
        cost_game_l: policy.map(|p| to_l(p.cost())),
        connected_taps: taps.len(),
        flowing_taps: active,
        blocked,
        epoch,
        world: mode.id(),
        reserve_revision: reserve.map(|r| r.revision()),
    })
}
/// An explicit user confirmation is a typed quote comparison, not a gas
/// consumption or environmental pulse. Currently fails closed because E202
/// has no actual authenticated GasField source. No caller can spend from a
/// UI quote, walking past, a stale revision or duplicate client message.
pub fn confirm_preview(
    previous: &GasPulsePreview,
    current: &GasPulsePreview,
    authenticated_actor: PlayerId,
) -> Result<(), PulseUnavailable> {
    if previous.actor != authenticated_actor || previous != current {
        return Err(PulseUnavailable::StaleConfirmation);
    }
    Err(current.blocked.clone())
}

// No production action-debit method until the separate real E202 gas source
// adapter can reserve/commit its exact authorized receipt atomically with
// this same field ledger. In particular, do NOT map a GasFieldId to an
// unrelated geological SourceId or pay/debit to fabricate a visible effect.
