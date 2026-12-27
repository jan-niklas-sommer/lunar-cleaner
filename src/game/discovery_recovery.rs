//! E200 isolated authoritative recovery transaction kernel. The *actual*
//! E199 confirmed full-clear journal is mandatory. Local visuals, timers,
//! client-supplied awards, and newly seen GLBs are never receipts. No direct
//! production activation: central caller must provide authenticated action
//! routing plus a real persistent/replicated reward authority and schema.
use crate::{
    balancing::Balancing,
    models::discoveries::{RecoveryState, RewardCategory, asset_spec},
    planet::{
        discoveries::{
            DiscoveryFamily, DiscoveryId, DiscoveryJournal, DiscoveryLayout, DiscoverySite,
        },
        grid::PlanetGrid,
        surface_query::{DepthSurface, RadialSurface, segment_cast},
        volume_round::VolumeRound,
    },
    session::{
        Players, Role, TICK_HZ,
        types::{OrderId, PlayerId},
    },
    vehicles::attachments::Paint,
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
const VERSION: u16 = 1;
const MAX_RECOVERIES: usize = 2048; // E199 technical site bound
const MAX_HOLD_TICKS: u64 = 60_000; // technical overflow bound, not gameplay tuning
const MAX_CENTS: u64 = 100_000_000_000; // exact finite cent/total encoding bound

/// Three explicitly configured, optional prizes, never ResearchNode unlocks.
/// Research notes are optional collectible findings; livery keys are actual
/// existing typed Paint variants. Currency is integer cents and requires a
/// versioned E101 wallet reconciliation adapter before it can be delivered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Prize {
    Livery { paint: Paint },
    ResearchFind { notes: u16 },
    Treasure { cents: u64 },
}
impl Prize {
    fn category(self) -> RewardCategory {
        match self {
            Self::Livery { .. } => RewardCategory::LiveryCosmetic,
            Self::ResearchFind { .. } => RewardCategory::ResearchFind,
            Self::Treasure { .. } => RewardCategory::Treasure,
        }
    }
    fn valid(self) -> bool {
        match self {
            Self::Livery { paint } => paint != Paint::Factory,
            Self::ResearchFind { notes } => notes > 0,
            Self::Treasure { cents } => cents > 0 && cents <= MAX_CENTS,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyRule {
    pub family: DiscoveryFamily,
    pub duration_s: f64,
    pub prize: Prize,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoverySettings {
    pub interaction_reach_m: f64,
    pub family: Vec<FamilyRule>,
}
impl RecoverySettings {
    pub fn validated_canonical(mut self) -> Result<Self, String> {
        if !self.interaction_reach_m.is_finite()
            || !(0.1..=12.).contains(&self.interaction_reach_m)
            || self.family.len() != DiscoveryFamily::ALL.len()
        {
            return Err("E200 invalid frozen recovery range/family list".into());
        }
        self.family.sort_by_key(|r| r.family);
        let mut paints = BTreeSet::new();
        for (rule, family) in self.family.iter().zip(DiscoveryFamily::ALL) {
            let ticks = rule.duration_s * TICK_HZ;
            if rule.family != family
                || !ticks.is_finite()
                || ticks < 1.
                || ticks > MAX_HOLD_TICKS as f64
                || !rule.prize.valid()
                || rule.prize.category() != asset_spec(family).reward
            {
                return Err(format!(
                    "E200 invalid configured recovery prize or duration: {}",
                    family.key()
                ));
            }
            if let Prize::Livery { paint } = rule.prize
                && !paints.insert(paint)
            {
                return Err("E200 duplicate livery definition across distinct families".into());
            }
        }
        Ok(self)
    }
    fn rule(&self, family: DiscoveryFamily) -> &FamilyRule {
        &self.family[family as usize]
    }
}

/// Authenticated order is from the existing transport Action; `epoch` is
/// the host's current local session generation, never a guest-generated
/// wall clock, token or elapsed-time estimate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecoveryAction {
    Start { id: DiscoveryId, reveal_seq: u64 },
    Cancel { id: DiscoveryId, attempt: u64 },
    Confirm { id: DiscoveryId, attempt: u64 },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryError {
    Unauthorized,
    WorldChanged,
    NotExposed,
    Blocked,
    OtherClaim,
    AlreadyRecovered,
    PlayerBusy,
    Stale,
    TooEarly,
    ClockOverflow,
    Capacity,
    RewardUnavailable,
    InvalidReward,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryAttempt {
    pub id: DiscoveryId,
    pub reveal_seq: u64,
    pub order: OrderId,
    pub token: u64,
    pub started_tick: u64,
    pub ready_tick: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantedPrize {
    Livery { paint: Paint, newly_unlocked: bool },
    ResearchFind { notes: u16 },
    Treasure { cents: u64 },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryReceipt {
    pub serial: u64,
    pub id: DiscoveryId,
    pub reveal_seq: u64,
    pub attempt: u64,
    pub claimant: PlayerId,
    pub confirmed_tick: u64,
    pub grant: GrantedPrize,
}
/// Authoritative durable receipt-derived optional collection; not a second
/// cash balance or automatic technology tree. Cosmetics must be gated by the
/// central real paint/application path; research finds are collectible notes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RewardBook {
    paints: BTreeSet<Paint>,
    research: BTreeMap<DiscoveryId, u16>,
    treasure_cents: u64,
}
impl RewardBook {
    pub fn owns_paint(&self, paint: Paint) -> bool {
        self.paints.contains(&paint)
    }
    pub fn research_notes(&self) -> u64 {
        self.research.values().map(|&n| u64::from(n)).sum()
    }
    pub fn treasure_cents(&self) -> u64 {
        self.treasure_cents
    }
    fn grant(&mut self, id: DiscoveryId, prize: Prize) -> Result<GrantedPrize, RecoveryError> {
        Ok(match prize {
            Prize::Livery { paint } => GrantedPrize::Livery {
                paint,
                newly_unlocked: self.paints.insert(paint),
            },
            Prize::ResearchFind { notes } => {
                if self.research.insert(id, notes).is_some() {
                    return Err(RecoveryError::AlreadyRecovered);
                }
                GrantedPrize::ResearchFind { notes }
            }
            Prize::Treasure { cents } => {
                self.treasure_cents = self
                    .treasure_cents
                    .checked_add(cents)
                    .filter(|n| *n <= MAX_CENTS)
                    .ok_or(RecoveryError::InvalidReward)?;
                GrantedPrize::Treasure { cents }
            }
        })
    }
}
/// Mandatory central adapter: stage an exact replacement accounting +
/// inventory state against the proposed confirmed receipt and resulting
/// receipt-backed collection. MUST be pure with respect to the ECS/IO and
/// fail if any category's actual downstream owner is absent. In particular
/// a treasure must NOT directly bump Ledger before E101/V4 earned totals
/// and versioned reward reconciliation have been validated together.
/// The trusted central adapter owns this type, not a component from clients.
pub trait RewardAuthority: Sized + Clone {
    /// Compare all actual mutable accounting/inventory state (including the
    /// host order/version stamp) against its immutable staged base.
    fn unchanged(&self, before: &Self) -> bool;
    fn stage(&self, receipt: &RecoveryReceipt, book: &RewardBook) -> Result<Self, String>;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoverySnapshot {
    pub version: u16,
    pub world: u64,
    pub settings: RecoverySettings,
    pub next_attempt: u64,
    pub receipts: Vec<RecoveryReceipt>,
}
/// Bounded host presentation state for the existing authenticated transient
/// transport. Durable reward receipts and exact reward authority must be
/// validated separately and installed before this message; no local grant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryLiveSnapshot {
    pub world: u64,
    pub confirmed_tick: u64,
    pub revision: u64,
    pub next_attempt: u64,
    pub receipt_floor: u64,
    pub active: Vec<RecoveryAttempt>,
}
#[derive(Resource, Clone, Debug)]
pub struct DiscoveryRecovery {
    world: u64,
    epoch: u64,
    settings: RecoverySettings,
    next_attempt: u64,
    revision: u64,
    presented_tick: Option<u64>,
    active: BTreeMap<DiscoveryId, RecoveryAttempt>,
    order_floor: BTreeMap<PlayerId, u32>,
    receipts: BTreeMap<DiscoveryId, RecoveryReceipt>,
    book: RewardBook,
}
/// Stage on immutable host state; commit both authoritative replacement
/// resources inside one exclusive system, after revalidating this revision.
/// No partially awarded state, no recover-on-animation-end or rejoin replay.
pub struct PreparedRecovery<A: RewardAuthority> {
    base_revision: u64,
    epoch: u64,
    world: u64,
    attempt: RecoveryAttempt,
    replacement: DiscoveryRecovery,
    authority: A,
    prior_authority: A,
    receipt: RecoveryReceipt,
}

/// Genuine authoritative current world/players/volume/journal. Host-only
/// callers construct this from existing session resources, never client data.
pub struct RecoveryContext<'a> {
    pub role: Role,
    pub players: &'a Players,
    pub values: &'a Balancing,
    pub grid: &'a PlanetGrid,
    pub volume: &'a VolumeRound,
    pub layout: &'a DiscoveryLayout,
    pub journal: &'a DiscoveryJournal,
    pub epoch: u64,
    pub tick: u64,
}
impl DiscoveryRecovery {
    pub fn new(
        layout: &DiscoveryLayout,
        settings: RecoverySettings,
        epoch: u64,
    ) -> Result<Self, String> {
        Ok(Self {
            world: layout.world,
            epoch,
            settings: settings.validated_canonical()?,
            next_attempt: 1,
            revision: 0,
            presented_tick: None,
            active: BTreeMap::new(),
            order_floor: BTreeMap::new(),
            receipts: BTreeMap::new(),
            book: RewardBook::default(),
        })
    }
    pub fn matches_world(&self, world: u64, epoch: u64) -> bool {
        self.world == world && self.epoch == epoch
    }
    pub fn book(&self) -> &RewardBook {
        &self.book
    }
    pub fn receipt(&self, id: DiscoveryId) -> Option<RecoveryReceipt> {
        self.receipts.get(&id).copied()
    }
    pub fn attempt(&self, id: DiscoveryId) -> Option<RecoveryAttempt> {
        self.active.get(&id).copied()
    }
    pub fn settings(&self) -> &RecoverySettings {
        &self.settings
    }
    pub fn active_attempts(&self) -> impl Iterator<Item = RecoveryAttempt> + '_ {
        self.active.values().copied()
    }
    fn bump(&mut self) -> Result<(), RecoveryError> {
        self.revision = self
            .revision
            .checked_add(1)
            .ok_or(RecoveryError::ClockOverflow)?;
        Ok(())
    }
    fn valid_world(&self, c: &RecoveryContext<'_>) -> Result<(), RecoveryError> {
        if c.role == Role::Guest {
            return Err(RecoveryError::Unauthorized);
        }
        if self.epoch != c.epoch
            || self.world != c.layout.world
            || !c.layout.same_world(c.volume, c.grid)
            || c.tick != c.volume.simulation_tick
            || c.journal.last_seen_seq() != c.volume.accounting.last_seq()
        {
            return Err(RecoveryError::WorldChanged);
        }
        Ok(())
    }
    fn player(&self, c: &RecoveryContext<'_>, id: PlayerId) -> Result<(), RecoveryError> {
        self.valid_world(c)?;
        if (id != PlayerId::HOST && id != PlayerId::GUEST)
            || (c.role == Role::Solo && id != PlayerId::HOST)
            || !c.players.get(id).is_some_and(|p| p.connected)
        {
            return Err(RecoveryError::Unauthorized);
        }
        Ok(())
    }
    fn exposure<'a>(
        &self,
        c: &'a RecoveryContext<'_>,
        id: DiscoveryId,
        reveal_seq: u64,
    ) -> Result<&'a DiscoverySite, RecoveryError> {
        if id.world != self.world {
            return Err(RecoveryError::WorldChanged);
        }
        let site = c.layout.site(id).ok_or(RecoveryError::NotExposed)?;
        if !c.journal.entry(id).is_some_and(|e| {
            e.confirmed_seq == reveal_seq
                && c.volume
                    .accounting
                    .last_seq()
                    .is_some_and(|f| reveal_seq <= f)
        }) || !site.fully_clear(c.volume, c.grid).unwrap_or(false)
        {
            return Err(RecoveryError::NotExposed);
        }
        Ok(site)
    }
    fn reachable(
        &self,
        c: &RecoveryContext<'_>,
        site: &DiscoverySite,
        id: PlayerId,
    ) -> Result<(), RecoveryError> {
        let p = c.players.get(id).ok_or(RecoveryError::Unauthorized)?;
        if !p.connected
            || p.vehicle.is_some()
            || p.using_tool
            || !p.motion.grounded
            || !p.pose.pos.is_finite()
        {
            return Err(RecoveryError::Blocked);
        }
        let d = p.pose.pos.try_normalize().ok_or(RecoveryError::Blocked)?;
        let radius = c.grid.radius();
        let bed = c
            .volume
            .relief
            .ground_radius(d)
            .ok_or(RecoveryError::Blocked)?;
        let feet_radius = p.pose.pos.length();
        // Use the actually authored player's ordinary footprint, not a larger
        // invisible interaction/collision body around the cosmetic discovery.
        let player_radius = c.values.homebase.collision_radius_m;
        if !player_radius.is_finite() || player_radius <= 0. || !bed.is_finite() || bed <= 0. {
            return Err(RecoveryError::Blocked);
        }
        let dist = d.angle_between(site.direction) * radius;
        let clear_edge = site.footprint_ref_m + player_radius * radius / bed;
        let reach = self.settings.interaction_reach_m * radius / bed;
        if !dist.is_finite() || dist < clear_edge || dist > clear_edge + reach {
            return Err(RecoveryError::Blocked);
        }
        let surface = DepthSurface::new(c.grid, c.volume);
        let floor = surface.outer_radius_m(d).ok_or(RecoveryError::Blocked)?;
        // Actual physics already says grounded. Do not recover from an invalid
        // pose inside an ice wall or far above its support surface.
        if feet_radius < floor - 0.03 || feet_radius - floor > 0.25 {
            return Err(RecoveryError::Blocked);
        }
        let height = c.values.bewegung.augenhoehe_m;
        if !height.is_finite() || height <= 0. {
            return Err(RecoveryError::Blocked);
        }
        let eye = p.pose.pos + d * height;
        let target = site.ground_pos + site.normal * (site.height_m * 0.55).max(0.06);
        let length = eye.distance(target);
        if !length.is_finite()
            || length
                > site.footprint_radius_m
                    + self.settings.interaction_reach_m
                    + player_radius
                    + height
        {
            return Err(RecoveryError::Blocked);
        }
        if segment_cast(&surface, eye, target)
            .map_err(|_| RecoveryError::Blocked)?
            .is_some_and(|hit| hit.distance_m + 0.02 < length)
        {
            return Err(RecoveryError::Blocked);
        }
        Ok(())
    }
    fn new_order(&self, o: OrderId) -> Result<(), RecoveryError> {
        if o.seq == 0
            || self
                .order_floor
                .get(&o.player)
                .is_some_and(|seq| o.seq <= *seq)
        {
            Err(RecoveryError::Stale)
        } else {
            Ok(())
        }
    }
    pub fn begin(
        &mut self,
        c: &RecoveryContext<'_>,
        order: OrderId,
        id: DiscoveryId,
        reveal_seq: u64,
    ) -> Result<RecoveryAttempt, RecoveryError> {
        self.player(c, order.player)?;
        if self.receipts.contains_key(&id) {
            return Err(RecoveryError::AlreadyRecovered);
        }
        let site = self.exposure(c, id, reveal_seq)?;
        self.reachable(c, site, order.player)?;
        if let Some(a) = self.active.get(&id) {
            return if a.order == order && a.reveal_seq == reveal_seq {
                Ok(*a)
            } else {
                Err(RecoveryError::OtherClaim)
            };
        }
        if self.active.values().any(|a| a.order.player == order.player) {
            return Err(RecoveryError::PlayerBusy);
        }
        self.new_order(order)?;
        let duration = (self.settings.rule(id.family).duration_s * TICK_HZ).ceil() as u64;
        let token = self.next_attempt;
        let next = token.checked_add(1).ok_or(RecoveryError::ClockOverflow)?;
        let ready_tick = c
            .tick
            .checked_add(duration)
            .ok_or(RecoveryError::ClockOverflow)?;
        let a = RecoveryAttempt {
            id,
            reveal_seq,
            order,
            token,
            started_tick: c.tick,
            ready_tick,
        };
        self.bump()?;
        self.next_attempt = next;
        self.order_floor.insert(order.player, order.seq);
        self.active.insert(id, a);
        Ok(a)
    }
    /// Explicit cancellation releases only exact matching current attempt. A
    /// repeated cancel is a harmless no-op. No receipt or reward is produced.
    pub fn cancel(
        &mut self,
        c: &RecoveryContext<'_>,
        order: OrderId,
        id: DiscoveryId,
        attempt: u64,
    ) -> Result<bool, RecoveryError> {
        self.player(c, order.player)?;
        if self.receipts.contains_key(&id) {
            return Err(RecoveryError::AlreadyRecovered);
        }
        let Some(a) = self.active.get(&id).copied() else {
            return Ok(false);
        };
        if a.order.player != order.player {
            return Err(RecoveryError::OtherClaim);
        }
        if a.token != attempt {
            return Ok(false);
        }
        self.new_order(order)?;
        self.bump()?;
        self.active.remove(&id);
        self.order_floor.insert(order.player, order.seq);
        Ok(true)
    }
    /// On the real host fixed schedule, invalidate moved-away/disconnected or
    /// no-longer-valid actors. Do NOT finish/grant just because the animation
    /// time elapsed; an actual explicit authenticated Confirm must follow.
    pub fn tick(&mut self, c: &RecoveryContext<'_>) -> Result<Vec<DiscoveryId>, RecoveryError> {
        self.valid_world(c)?;
        let invalid = self
            .active
            .values()
            .filter(|a| {
                self.player(c, a.order.player)
                    .and_then(|_| self.exposure(c, a.id, a.reveal_seq))
                    .and_then(|site| self.reachable(c, site, a.order.player))
                    .is_err()
            })
            .map(|a| a.id)
            .collect::<Vec<_>>();
        if !invalid.is_empty() {
            self.bump()?;
            for id in &invalid {
                self.active.remove(id);
            }
        }
        Ok(invalid)
    }
    /// Host transport connection replacement must call this after dropping old
    /// Inbox actions. A guest reconnect does not inherit someone else's attempt
    /// or old input high water, and durable receipts are unaffected.
    pub fn reset_player_connection(&mut self, id: PlayerId) -> Result<(), RecoveryError> {
        self.bump()?;
        self.active.retain(|_, a| a.order.player != id);
        self.order_floor.remove(&id);
        Ok(())
    }
    pub fn prepare_confirm<A: RewardAuthority>(
        &self,
        c: &RecoveryContext<'_>,
        order: OrderId,
        id: DiscoveryId,
        attempt: u64,
        authority: &A,
    ) -> Result<PreparedRecovery<A>, RecoveryError> {
        self.player(c, order.player)?;
        if self.receipts.contains_key(&id) {
            return Err(RecoveryError::AlreadyRecovered);
        }
        let a = self.active.get(&id).copied().ok_or(RecoveryError::Stale)?;
        if a.token != attempt {
            return Err(RecoveryError::Stale);
        }
        if a.order.player != order.player {
            return Err(RecoveryError::OtherClaim);
        }
        self.new_order(order)?;
        let site = self.exposure(c, id, a.reveal_seq)?;
        self.reachable(c, site, order.player)?;
        if c.tick < a.ready_tick {
            return Err(RecoveryError::TooEarly);
        }
        if self.receipts.len() >= MAX_RECOVERIES {
            return Err(RecoveryError::Capacity);
        }
        let mut replacement = self.clone();
        let grant = replacement
            .book
            .grant(id, self.settings.rule(id.family).prize)?;
        let serial = self.receipts.len() as u64 + 1;
        let r = RecoveryReceipt {
            serial,
            id,
            reveal_seq: a.reveal_seq,
            attempt,
            claimant: order.player,
            confirmed_tick: c.tick,
            grant,
        };
        replacement.receipts.insert(id, r);
        replacement.active.remove(&id);
        replacement.order_floor.insert(order.player, order.seq);
        replacement.bump()?;
        let staged = authority
            .stage(&r, &replacement.book)
            .map_err(|_| RecoveryError::RewardUnavailable)?;
        Ok(PreparedRecovery {
            base_revision: self.revision,
            epoch: self.epoch,
            world: self.world,
            attempt: a,
            replacement,
            authority: staged,
            prior_authority: authority.clone(),
            receipt: r,
        })
    }
    /// Final exclusive installation. Revalidate actual epoch, ownership,
    /// reservation and live pose; stage and install in one exclusive host system
    /// without any intervening Ledger or inventory writer (same tick contract).
    /// A stale competing commit or canceled attempt cannot install either copy.
    pub fn commit<A: RewardAuthority>(
        &mut self,
        c: &RecoveryContext<'_>,
        authority: &mut A,
        p: PreparedRecovery<A>,
    ) -> Result<RecoveryReceipt, RecoveryError> {
        self.player(c, p.receipt.claimant)?;
        if p.world != self.world
            || p.epoch != self.epoch
            || p.base_revision != self.revision
            || self.active.get(&p.attempt.id) != Some(&p.attempt)
            || c.tick != p.receipt.confirmed_tick
            || !authority.unchanged(&p.prior_authority)
        {
            return Err(RecoveryError::Stale);
        }
        let site = self.exposure(c, p.receipt.id, p.receipt.reveal_seq)?;
        self.reachable(c, site, p.receipt.claimant)?;
        let receipt = p.receipt;
        *authority = p.authority;
        *self = p.replacement;
        Ok(receipt)
    }
    pub fn live_snapshot(
        &self,
        c: &RecoveryContext<'_>,
    ) -> Result<RecoveryLiveSnapshot, RecoveryError> {
        self.valid_world(c)?;
        Ok(RecoveryLiveSnapshot {
            world: self.world,
            confirmed_tick: c.tick,
            revision: self.revision,
            next_attempt: self.next_attempt,
            receipt_floor: self.receipts.len() as u64,
            active: self.active.values().copied().collect(),
        })
    }
    /// Guest presentation state only. Call after the real validated snapshot
    /// containing exact durable recovery/E199/accounting state was published.
    /// The authenticated transport must pair this message to that same depth
    /// frame, not trust a client-supplied sequence or accept stale epochs.
    pub fn install_guest_live(
        &mut self,
        c: &RecoveryContext<'_>,
        live: RecoveryLiveSnapshot,
    ) -> Result<(), RecoveryError> {
        if c.role != Role::Guest {
            return Err(RecoveryError::Unauthorized);
        }
        if !self.matches_world(c.layout.world, c.epoch)
            || live.world != self.world
            || !c.layout.same_world(c.volume, c.grid)
            || c.tick != c.volume.simulation_tick
            || live.confirmed_tick != c.tick
            || c.journal.last_seen_seq() != c.volume.accounting.last_seq()
            || live.receipt_floor != self.receipts.len() as u64
        {
            return Err(RecoveryError::WorldChanged);
        }
        if live.active.len() > 2
            || live.revision < self.revision
            || live.next_attempt < self.next_attempt
            || self.presented_tick.is_some_and(|t| t > c.tick)
        {
            return Err(RecoveryError::Stale);
        }
        let mut active = BTreeMap::new();
        let mut owners = BTreeSet::new();
        let mut tokens = BTreeSet::new();
        for a in live.active {
            let id = a.order.player;
            if !(id == PlayerId::HOST || id == PlayerId::GUEST)
                || !c.players.get(id).is_some_and(|p| p.connected)
                || a.order.seq == 0
                || a.token == 0
                || a.token >= live.next_attempt
                || a.started_tick > c.tick
                || a.started_tick.checked_add(
                    (self.settings.rule(a.id.family).duration_s * TICK_HZ).ceil() as u64,
                ) != Some(a.ready_tick)
                || self.receipts.contains_key(&a.id)
                || !owners.insert(id)
                || !tokens.insert(a.token)
                || self.exposure(c, a.id, a.reveal_seq).is_err()
                || active.insert(a.id, a).is_some()
            {
                return Err(RecoveryError::Stale);
            }
        }
        if self.presented_tick.is_some() && live.revision == self.revision && active != self.active
        {
            return Err(RecoveryError::Stale);
        }
        self.active = active;
        self.revision = live.revision;
        self.next_attempt = live.next_attempt;
        self.presented_tick = Some(c.tick);
        Ok(())
    }
    pub fn snapshot(&self) -> RecoverySnapshot {
        let mut receipts = self.receipts.values().copied().collect::<Vec<_>>();
        receipts.sort_by_key(|r| r.serial);
        RecoverySnapshot {
            version: VERSION,
            world: self.world,
            settings: self.settings.clone(),
            next_attempt: self.next_attempt,
            receipts,
        }
    }
    /// Active reservations intentionally cancel on save/load/host restart;
    /// their tokens are never reused. Persist actual receipts and frozen rules in
    /// the same validated snapshot as the downstream real reward authority.
    pub fn restore(
        layout: &DiscoveryLayout,
        journal: &DiscoveryJournal,
        frozen_settings: &RecoverySettings,
        snapshot: RecoverySnapshot,
        epoch: u64,
        tick: u64,
    ) -> Result<Self, String> {
        if snapshot.version != VERSION
            || snapshot.world != layout.world
            || journal.snapshot().world != layout.world
            || snapshot.next_attempt == 0
            || snapshot.receipts.len() > MAX_RECOVERIES
        {
            return Err("E200 incompatible recovery archive".into());
        }
        let mut state = Self::new(layout, snapshot.settings.clone(), epoch)?;
        if state.settings != snapshot.settings || &state.settings != frozen_settings {
            return Err("E200 recovery archive rules not canonical".into());
        }
        let mut tokens = BTreeSet::new();
        let mut last_tick = 0;
        for (i, r) in snapshot.receipts.into_iter().enumerate() {
            if r.serial != i as u64 + 1
                || r.id.world != layout.world
                || layout.site(r.id).is_none()
                || !journal
                    .entry(r.id)
                    .is_some_and(|e| e.confirmed_seq == r.reveal_seq)
                || r.attempt == 0
                || r.attempt >= snapshot.next_attempt
                || !tokens.insert(r.attempt)
                || !(r.claimant == PlayerId::HOST || r.claimant == PlayerId::GUEST)
                || r.confirmed_tick < last_tick
                || r.confirmed_tick > tick
                || state.receipts.contains_key(&r.id)
            {
                return Err("E200 invalid/duplicate/unconfirmed durable receipt".into());
            }
            let expected = state
                .book
                .grant(r.id, state.settings.rule(r.id.family).prize)
                .map_err(|_| "E200 invalid archive prize")?;
            if expected != r.grant {
                return Err("E200 altered award/duplicate livery receipt".into());
            }
            last_tick = r.confirmed_tick;
            state.receipts.insert(r.id, r);
        }
        state.next_attempt = snapshot.next_attempt;
        Ok(state)
    }
    pub fn visual(&self, id: DiscoveryId, tick: u64) -> RecoveryState {
        if let Some(r) = self.receipt(id) {
            return RecoveryState::Recovered {
                discovery_seq: r.reveal_seq,
                receipt: r.serial,
            };
        }
        if let Some(a) = self.attempt(id) {
            let fraction = tick
                .saturating_sub(a.started_tick)
                .min(a.ready_tick - a.started_tick) as f64
                / (a.ready_tick - a.started_tick) as f64;
            let elapsed = fraction * f64::from(asset_spec(id.family).motion_duration_s);
            return RecoveryState::Active {
                discovery_seq: a.reveal_seq,
                attempt: a.token,
                elapsed_s: elapsed as f32,
            };
        }
        RecoveryState::Idle
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::{ToolFamily, WorldSeed},
        economy::{ledger::Ledger, volume::VolumeAccounting},
        game::home_base::HomeBase,
        models::discoveries::{DISCOVERY_ASSETS, RecoveryFrame},
        planet::{
            discoveries::{DiscoveryConfig, FamilySpec},
            excavation::VolumeHit,
        },
        session::types::{Cause, HitShape, PlayerPose, SurfaceHit},
        tools::{thermal::ThermalHit, use_tool::travel},
    };
    use bevy::math::DVec3;
    fn settings() -> RecoverySettings {
        RecoverySettings {
            interaction_reach_m: 1.5,
            family: DISCOVERY_ASSETS
                .iter()
                .map(|a| FamilyRule {
                    family: a.family,
                    duration_s: 3. / TICK_HZ,
                    prize: match a.reward {
                        RewardCategory::LiveryCosmetic => Prize::Livery {
                            paint: if a.family == DiscoveryFamily::GiantCreature {
                                Paint::Petrol
                            } else {
                                Paint::Plum
                            },
                        },
                        RewardCategory::ResearchFind => Prize::ResearchFind { notes: 2 },
                        RewardCategory::Treasure => Prize::Treasure { cents: 100 },
                    },
                })
                .collect(),
        }
    }
    struct Fixture {
        values: Balancing,
        grid: PlanetGrid,
        volume: VolumeRound,
        layout: DiscoveryLayout,
        journal: DiscoveryJournal,
        players: Players,
        ledger: Ledger,
    }
    impl Fixture {
        fn new() -> Self {
            let (values, settings) =
                Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
            let profile = settings
                .unwrap()
                .freeze(WorldSeed(42), &values.welt)
                .unwrap();
            let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
            let home = HomeBase::preview(&grid, &values.homebase);
            let volume = VolumeRound::new(profile, &grid, &home).unwrap();
            let config = DiscoveryConfig {
                min_gap_m: 4.,
                attempts_per_family: 4096,
                family: DISCOVERY_ASSETS
                    .iter()
                    .map(|a| FamilySpec {
                        family: a.family,
                        count: if matches!(
                            a.family,
                            DiscoveryFamily::Fossil | DiscoveryFamily::Treasure
                        ) {
                            1
                        } else {
                            0
                        },
                        footprint_radius_m: a.footprint_radius_m,
                        model_height_m: a.model_height_m,
                        burial_cover_m: 2.5,
                        outline_cover_m: 0.8,
                        biomes: [true; 6],
                        min_biome_weight: 0.12,
                        max_slope_deg: 30.,
                        bed_tolerance_m: 0.4,
                        dry_bed: true,
                        scanner_min_level: 2,
                    })
                    .collect(),
            };
            let layout = DiscoveryLayout::generate(&volume, &grid, &home, config, &[]).unwrap();
            let journal = DiscoveryJournal::new(&layout);
            Self {
                values,
                grid,
                volume,
                layout,
                journal,
                players: Players::default(),
                ledger: Ledger::default(),
            }
        }
        fn ctx(&self) -> RecoveryContext<'_> {
            RecoveryContext {
                role: Role::Host,
                players: &self.players,
                values: &self.values,
                grid: &self.grid,
                volume: &self.volume,
                layout: &self.layout,
                journal: &self.journal,
                epoch: 7,
                tick: self.volume.simulation_tick,
            }
        }
        fn site(&self, family: DiscoveryFamily) -> DiscoverySite {
            self.layout
                .sites()
                .find(|s| s.id.family == family)
                .unwrap()
                .clone()
        }
        fn expose(&mut self, site: &DiscoverySite) -> u64 {
            // Actual ordinary E97 disc offer / E101 confirmation, no direct
            // voxel writes or synthetic E199 event. Fixture-only virtual tool.
            let thermal = ThermalHit {
                family: ToolFamily::Plasma,
                energy_uj: 1_000_000_000_000_000,
            };
            let (report, receipt) = self
                .volume
                .process(
                    &self.grid,
                    &self.values,
                    &mut self.ledger,
                    &[VolumeHit {
                        surface: SurfaceHit {
                            cause: Cause::Player(PlayerId::HOST),
                            shape: HitShape::Disc {
                                center: site.direction,
                                radius_m: site.footprint_ref_m + 2.7,
                            },
                            max_area_m2: None,
                            thermal: Some(thermal),
                        },
                        thermal,
                    }],
                )
                .unwrap();
            let entries = self
                .journal
                .observe_confirmed(
                    Role::Host,
                    &self.layout,
                    &self.volume,
                    &self.grid,
                    &report,
                    &receipt.unwrap(),
                )
                .unwrap();
            assert!(entries.iter().any(|e| e.id == site.id));
            assert!(site.fully_clear(&self.volume, &self.grid).unwrap());
            self.volume
                .accounting
                .validate(&self.ledger, self.grid.len())
                .unwrap();
            self.journal.entry(site.id).unwrap().confirmed_seq
        }
        fn player_near(
            &mut self,
            r: &DiscoveryRecovery,
            site: &DiscoverySite,
            id: PlayerId,
            start: usize,
        ) -> PlayerPose {
            let x = DVec3::X.reject_from_normalized(site.direction).normalize();
            let z = site.direction.cross(x).normalize();
            for i in start..start + 16 {
                let a = i as f64 * std::f64::consts::TAU / 16.;
                let d = travel(
                    site.direction,
                    (x * a.cos() + z * a.sin()).normalize(),
                    site.footprint_ref_m + 0.9,
                    self.grid.radius(),
                );
                let floor = DepthSurface::new(&self.grid, &self.volume)
                    .outer_radius_m(d)
                    .unwrap();
                let pos = d * floor;
                let pose = PlayerPose {
                    pos,
                    look: (site.ground_pos - pos).normalize(),
                };
                self.players.join(id, pose);
                let p = self.players.get_mut(id).unwrap();
                p.pose = pose;
                p.motion.grounded = true;
                p.vehicle = None;
                p.using_tool = false;
                if r.reachable(&self.ctx(), site, id).is_ok() {
                    return pose;
                }
            }
            panic!(
                "real thawed site must offer actual grounded interaction outside original GLB footprint"
            );
        }
        fn advance(&mut self, ticks: u64) {
            for _ in 0..ticks {
                let (_, r) = self
                    .volume
                    .process(&self.grid, &self.values, &mut self.ledger, &[])
                    .unwrap();
                assert!(r.is_none());
            }
        }
        fn authority(&self) -> CollectionFixture {
            CollectionFixture {
                ledger: self.ledger.clone(),
                accounting: self.volume.accounting.clone(),
                values: self.values.clone(),
                hexes: self.grid.len(),
                book: RewardBook::default(),
                version: 0,
                available: true,
            }
        }
    }
    /// A narrowly named technical CPU adapter against the actual E101 ledger
    /// and accounting. Only research notes are modeled as a separate optional
    /// collection. No pretend production livery gate or new credit schema.
    #[derive(Clone)]
    struct CollectionFixture {
        ledger: Ledger,
        accounting: VolumeAccounting,
        values: Balancing,
        hexes: usize,
        book: RewardBook,
        version: u64,
        available: bool,
    }
    impl RewardAuthority for CollectionFixture {
        fn unchanged(&self, prev: &Self) -> bool {
            self.version == prev.version
                && self.available == prev.available
                && self.book == prev.book
                && self.accounting == prev.accounting
                && self.ledger.money.to_bits() == prev.ledger.money.to_bits()
                && self.ledger.earned.to_bits() == prev.ledger.earned.to_bits()
                && self.ledger.completed == prev.ledger.completed
                && self.ledger.last_bonus == prev.ledger.last_bonus
        }
        fn stage(&self, r: &RecoveryReceipt, book: &RewardBook) -> Result<Self, String> {
            if !self.available {
                return Err("test adapter disabled".into());
            }
            let mut s = self.clone();
            match r.grant {
                GrantedPrize::ResearchFind { .. } => {
                    s.book = book.clone();
                }
                GrantedPrize::Treasure { cents } => {
                    // Demonstrate why direct money/sum changes are NOT a
                    // production reward adapter: E101 must reject this real
                    // unchanged volume accounting and phantom earned income.
                    let amount = cents as f64 * 0.01;
                    s.ledger.money += amount;
                    s.ledger.earned += amount;
                    assert!(s.accounting.validate(&s.ledger, s.hexes).is_err());
                    return Err("real E101 needs a versioned reward reconciliation".into());
                }
                _ => return Err("no production livery entitlement owner".into()),
            }
            s.accounting.validate(&s.ledger, s.hexes)?;
            s.accounting.validate_wallet(&s.ledger, &s.values)?;
            s.version += 1;
            Ok(s)
        }
    }
    fn order(player: PlayerId, seq: u32) -> OrderId {
        OrderId { player, seq }
    }
    #[test]
    fn e200_actual_recovery_host_reservations_cancellation_commit_and_rejoin() {
        let mut f = Fixture::new();
        let site = f.site(DiscoveryFamily::Fossil);
        let (h, g) = (PlayerId::HOST, PlayerId::GUEST);
        f.players.join(
            h,
            PlayerPose {
                pos: site.direction * (f.grid.radius() + 12.),
                look: site.direction,
            },
        );
        let mut r = DiscoveryRecovery::new(&f.layout, settings(), 7).unwrap();
        assert_eq!(
            r.begin(&f.ctx(), order(h, 1), site.id, 1),
            Err(RecoveryError::NotExposed)
        );
        let seq = f.expose(&site);
        let near = f.player_near(&r, &site, h, 0);
        f.player_near(&r, &site, g, 8);
        let a = r.begin(&f.ctx(), order(h, 1), site.id, seq).unwrap();
        assert_eq!(r.begin(&f.ctx(), order(h, 1), site.id, seq), Ok(a));
        assert_eq!(
            r.begin(&f.ctx(), order(g, 1), site.id, seq),
            Err(RecoveryError::OtherClaim)
        );
        let mut authority = f.authority();
        assert!(matches!(
            r.prepare_confirm(&f.ctx(), order(h, 2), site.id, a.token, &authority),
            Err(RecoveryError::TooEarly)
        ));
        assert!(
            !r.cancel(&f.ctx(), order(h, 2), site.id, a.token + 1)
                .unwrap()
        );
        assert!(r.cancel(&f.ctx(), order(h, 2), site.id, a.token).unwrap());
        assert!(!r.cancel(&f.ctx(), order(h, 2), site.id, a.token).unwrap());
        let b = r.begin(&f.ctx(), order(h, 3), site.id, seq).unwrap();
        assert!(b.token > a.token);
        f.players.get_mut(h).unwrap().pose.pos += DVec3::splat(100.);
        assert_eq!(r.tick(&f.ctx()).unwrap(), vec![site.id]);
        f.players.get_mut(h).unwrap().pose = near;
        let c = r.begin(&f.ctx(), order(g, 2), site.id, seq).unwrap();
        assert!(c.token > b.token);
        f.advance(1);
        let active = RecoveryFrame::sample(
            asset_spec(site.id.family),
            seq,
            r.visual(site.id, f.volume.simulation_tick),
        )
        .unwrap();
        assert!(active.progress > 0. && active.progress < 1. && !active.recovered);
        f.advance(3);
        assert!(r.receipt(site.id).is_none() && r.book().research_notes() == 0);
        assert!(r.tick(&f.ctx()).unwrap().is_empty());
        let live = r.live_snapshot(&f.ctx()).unwrap();
        let mut peer = DiscoveryRecovery::restore(
            &f.layout,
            &f.journal,
            r.settings(),
            r.snapshot(),
            21,
            f.volume.simulation_tick,
        )
        .unwrap();
        let mut peer_ctx = f.ctx();
        peer_ctx.role = Role::Guest;
        peer_ctx.epoch = 21;
        peer.install_guest_live(&peer_ctx, live.clone()).unwrap();
        assert_eq!(
            peer.visual(site.id, f.volume.simulation_tick),
            r.visual(site.id, f.volume.simulation_tick)
        );
        let mut tampered_live = live.clone();
        tampered_live.active[0].ready_tick += 1;
        assert!(peer.install_guest_live(&peer_ctx, tampered_live).is_err());
        assert!(peer.receipt(site.id).is_none() && peer.book().research_notes() == 0);
        let mut guest_ctx = f.ctx();
        guest_ctx.role = Role::Guest;
        assert!(matches!(
            r.prepare_confirm(&guest_ctx, order(g, 3), site.id, c.token, &authority),
            Err(RecoveryError::Unauthorized)
        ));
        let mut wrong_tick = f.ctx();
        wrong_tick.tick += 1;
        assert!(matches!(
            r.prepare_confirm(&wrong_tick, order(g, 3), site.id, c.token, &authority),
            Err(RecoveryError::WorldChanged)
        ));
        authority.available = false;
        let pre = r.snapshot();
        assert!(matches!(
            r.prepare_confirm(&f.ctx(), order(g, 3), site.id, c.token, &authority),
            Err(RecoveryError::RewardUnavailable)
        ));
        assert_eq!(r.snapshot(), pre);
        authority.available = true;
        let staged = r
            .prepare_confirm(&f.ctx(), order(g, 3), site.id, c.token, &authority)
            .unwrap();
        authority.version += 1;
        assert_eq!(
            r.commit(&f.ctx(), &mut authority, staged),
            Err(RecoveryError::Stale)
        );
        assert_eq!(r.snapshot(), pre);
        let ready = r
            .prepare_confirm(&f.ctx(), order(g, 3), site.id, c.token, &authority)
            .unwrap();
        let real = r.commit(&f.ctx(), &mut authority, ready).unwrap();
        assert_eq!(real.grant, GrantedPrize::ResearchFind { notes: 2 });
        assert_eq!(real.claimant, g);
        assert_eq!(r.book().research_notes(), 2);
        assert_eq!(r.book(), &authority.book);
        assert_eq!(authority.ledger.earned.to_bits(), f.ledger.earned.to_bits());
        assert!(matches!(
            r.prepare_confirm(&f.ctx(), order(g, 4), site.id, c.token, &authority),
            Err(RecoveryError::AlreadyRecovered)
        ));
        let stored = r.snapshot();
        let bytes = serde_json::to_vec(&stored).unwrap();
        let decoded = serde_json::from_slice(&bytes).unwrap();
        let restored = DiscoveryRecovery::restore(
            &f.layout,
            &f.journal,
            r.settings(),
            decoded,
            8,
            f.volume.simulation_tick,
        )
        .unwrap();
        assert_eq!(restored.snapshot(), stored);
        assert_eq!(restored.book(), r.book());
        assert!(restored.active_attempts().next().is_none());
        let mut tampered = stored.clone();
        tampered.receipts[0].grant = GrantedPrize::ResearchFind { notes: 3 };
        assert!(
            DiscoveryRecovery::restore(
                &f.layout,
                &f.journal,
                r.settings(),
                tampered,
                8,
                f.volume.simulation_tick
            )
            .is_err()
        );
        let mut duplicate = stored.clone();
        duplicate.receipts.push(duplicate.receipts[0]);
        assert!(
            DiscoveryRecovery::restore(
                &f.layout,
                &f.journal,
                r.settings(),
                duplicate,
                8,
                f.volume.simulation_tick
            )
            .is_err()
        );
        eprintln!(
            "E200 actual E97 fossil {:?}, E199 seq={seq}, recovery durable receipt={} claimant={:?}; real E101 wallet unchanged; no duplicate/cancel/rejoin grant",
            site.id, real.serial, real.claimant
        );
    }
    #[test]
    fn e200_actual_treasure_recovery_fails_closed_against_unversioned_real_e101() {
        let mut f = Fixture::new();
        let site = f.site(DiscoveryFamily::Treasure);
        let h = PlayerId::HOST;
        let seq = f.expose(&site);
        let mut r = DiscoveryRecovery::new(&f.layout, settings(), 7).unwrap();
        f.player_near(&r, &site, h, 0);
        let a = r.begin(&f.ctx(), order(h, 1), site.id, seq).unwrap();
        f.advance(4);
        let authority = f.authority();
        let snap = r.snapshot();
        assert!(matches!(
            r.prepare_confirm(&f.ctx(), order(h, 2), site.id, a.token, &authority),
            Err(RecoveryError::RewardUnavailable)
        ));
        assert_eq!(r.snapshot(), snap);
        assert_eq!(r.book().treasure_cents(), 0);
        assert!(r.receipt(site.id).is_none());
        assert_eq!(authority.ledger.money.to_bits(), f.ledger.money.to_bits());
        assert!(r.cancel(&f.ctx(), order(h, 2), site.id, a.token).unwrap());
        assert!(r.receipt(site.id).is_none());
    }
}
