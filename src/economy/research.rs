//! E128 authority-side team research. E113 supplies frozen prices and
//! factors. This module owns only the five-track structural progression.
//! No second wallet, no local guest mutation, no new weapon/simulation logic.
use crate::{
    balancing::campaign::{CampaignSettings, PurchaseCurve, ResearchSettings},
    economy::ledger::{BuyError, Ledger},
    session::{
        Players, Role,
        types::{OrderId, PlayerId},
    },
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const SNAPSHOT_VERSION: u32 = 1;
pub const TREE_VERSION: u32 = 1;
const LEVELS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ResearchTrack {
    Thermodynamics = 0,
    Geology = 1,
    Engineering = 2,
    Robotics = 3,
    Plasma = 4,
}
impl ResearchTrack {
    pub const ALL: [Self; 5] = [
        Self::Thermodynamics,
        Self::Geology,
        Self::Engineering,
        Self::Robotics,
        Self::Plasma,
    ];
    pub const fn index(self) -> usize {
        self as usize
    }
    pub const fn key(self) -> &'static str {
        match self {
            Self::Thermodynamics => "thermodynamik",
            Self::Geology => "geologie",
            Self::Engineering => "maschinenbau",
            Self::Robotics => "robotik",
            Self::Plasma => "plasmatechnologie",
        }
    }
    pub const fn locale_key(self) -> &'static str {
        match self {
            Self::Thermodynamics => "research.thermodynamics",
            Self::Geology => "research.geology",
            Self::Engineering => "research.engineering",
            Self::Robotics => "research.robotics",
            Self::Plasma => "research.plasma",
        }
    }
    fn curve(self, settings: &ResearchSettings) -> &PurchaseCurve {
        match self {
            Self::Thermodynamics => &settings.thermodynamik,
            Self::Geology => &settings.geologie,
            Self::Engineering => &settings.maschinenbau,
            Self::Robotics => &settings.robotik,
            Self::Plasma => &settings.plasmatechnologie,
        }
    }
}

/// A specific purchased rank, not "buy the next rank". UI and transport
/// carry this exact target so two simultaneous rank-1 clicks can't purchase
/// rank 2 for the price/UI confirmation of rank 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ResearchNode {
    pub track: ResearchTrack,
    pub level: u8,
}
impl ResearchNode {
    pub const fn new(track: ResearchTrack, level: u8) -> Self {
        Self { track, level }
    }
    pub const fn valid(self) -> bool {
        self.level >= 1 && self.level <= LEVELS
    }
}

/// The fixed versioned *topology*: E113 deliberately contains price/effect
/// curves only, so no undisclosed extra numeric game values are introduced.
/// These are optional research dependencies, not mandatory planet unlocks.
pub fn prerequisites(node: ResearchNode) -> Option<Vec<ResearchNode>> {
    use ResearchTrack::*;
    if !node.valid() {
        return None;
    }
    let n = ResearchNode::new;
    let mut p = Vec::with_capacity(3);
    if node.level > 1 {
        p.push(n(node.track, node.level - 1));
    }
    match (node.track, node.level) {
        (Engineering, 2) => p.push(n(Thermodynamics, 1)),
        (Engineering, 3) => p.push(n(Geology, 1)),
        (Robotics, 1) => p.push(n(Engineering, 1)),
        (Robotics, 2) => p.push(n(Engineering, 2)),
        (Robotics, 3) => p.push(n(Thermodynamics, 2)),
        (Plasma, 1) => {
            p.push(n(Thermodynamics, 1));
            p.push(n(Geology, 1));
        }
        (Plasma, 2) => {
            p.push(n(Thermodynamics, 2));
            p.push(n(Geology, 2));
        }
        (Plasma, 3) => {
            p.push(n(Thermodynamics, 3));
            p.push(n(Engineering, 2));
        }
        _ => {}
    }
    Some(p)
}
pub fn all_nodes() -> impl Iterator<Item = ResearchNode> {
    ResearchTrack::ALL
        .into_iter()
        .flat_map(|t| (1..=LEVELS).map(move |l| ResearchNode::new(t, l)))
}
fn topology() -> BTreeMap<ResearchNode, Vec<ResearchNode>> {
    all_nodes()
        .map(|n| (n, prerequisites(n).unwrap()))
        .collect()
}
/// Validate completeness, edges and reachability before consuming any
/// wallet. A test can exercise malformed topology without altering code.
fn topological_order(
    graph: &BTreeMap<ResearchNode, Vec<ResearchNode>>,
) -> Result<Vec<ResearchNode>, String> {
    let nodes = all_nodes().collect::<BTreeSet<_>>();
    if graph.keys().copied().collect::<BTreeSet<_>>() != nodes {
        return Err("Research graph missing/unknown nodes".into());
    }
    for (&node, edges) in graph {
        if edges
            .iter()
            .any(|parent| !nodes.contains(parent) || *parent == node)
            || edges.iter().collect::<BTreeSet<_>>().len() != edges.len()
            || (node.level > 1 && !edges.contains(&ResearchNode::new(node.track, node.level - 1)))
        {
            return Err(format!(
                "Invalid prerequisite for {}:{}",
                node.track.key(),
                node.level
            ));
        }
    }
    let mut order = Vec::new();
    let mut done = BTreeSet::new();
    while done.len() < nodes.len() {
        let ready = graph
            .iter()
            .find(|(node, p)| !done.contains(*node) && p.iter().all(|n| done.contains(n)))
            .map(|(&n, _)| n);
        let Some(node) = ready else {
            return Err("Research prerequisite cycle".into());
        };
        done.insert(node);
        order.push(node);
    }
    Ok(order)
}
fn validate_levels(levels: [u8; 5]) -> Result<(), String> {
    if levels.iter().any(|&v| v > LEVELS) {
        return Err("Research rank outside supported range".into());
    }
    for node in all_nodes() {
        if levels[node.track.index()] < node.level {
            continue;
        }
        for p in prerequisites(node).unwrap() {
            if levels[p.track.index()] < p.level {
                return Err(format!(
                    "Missing prerequisite {}:{} for {}:{}",
                    p.track.key(),
                    p.level,
                    node.track.key(),
                    node.level
                ));
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuoteStatus {
    Ready,
    InvalidTarget,
    AlreadyOwned,
    OutOfSequence,
    MissingPrerequisite,
    InsufficientFunds,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ResearchQuote {
    pub node: ResearchNode,
    pub status: QuoteStatus,
    pub current_rank: u8,
    pub price: Option<f64>,
    pub current_factor: f64,
    pub target_factor: Option<f64>,
    pub prerequisites: Vec<ResearchNode>,
    pub missing: Vec<ResearchNode>,
}

/// UI and game adapter consume the same frozen factor exactly once.
/// Multiple names describe distinct consumers, not compounded effects.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResearchEffects {
    pub normal_heat: f64,
    pub scanner_range: f64,
    pub resource_yield: f64,
    pub machine_storage_capacity: f64,
    pub machine_drive_efficiency: f64,
    pub autonomous_route_efficiency: f64,
    pub plasma_process: f64,
}

impl Default for ResearchEffects {
    fn default() -> Self {
        Self {
            normal_heat: 1.,
            scanner_range: 1.,
            resource_yield: 1.,
            machine_storage_capacity: 1.,
            machine_drive_efficiency: 1.,
            autonomous_route_efficiency: 1.,
            plasma_process: 1.,
        }
    }
}
impl ResearchEffects {
    pub fn from_state(state: Option<&ResearchState>) -> Self {
        state.map(ResearchState::effects).unwrap_or_default()
    }
    /// Abstract game melt offer only: the fantasy Plasma family is deliberately
    /// separate from ordinary heat; never compound two research factors.
    pub fn melt_factor(self, family: crate::balancing::strata::ToolFamily) -> f64 {
        if family == crate::balancing::strata::ToolFamily::Plasma {
            self.plasma_process
        } else {
            self.normal_heat
        }
    }
}
/// Keep legacy/rank-zero arithmetic bit-identical. A custom pathological
/// profile may never emit nonfinite capacities or movement demands.
pub(crate) fn checked_scale(base: f64, factor: f64, consumer: &str) -> f64 {
    if factor == 1. || base == 0. {
        return base;
    }
    let scaled = base * factor;
    if !scaled.is_finite() || scaled <= 0. {
        error!(
            "Forschungsfaktor fuer {consumer} nicht darstellbar; unveraenderter Basiswert {base}"
        );
        base
    } else {
        scaled
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResearchRequest {
    // Sender/sequence are the normal validated authority Action order;
    // a guest payload must NOT be allowed to invent or replace them.
    pub order: OrderId,
    pub target: ResearchNode,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PurchaseStatus {
    Purchased,
    AlreadyOwned,
    Unauthorized,
    InvalidSequence,
    StaleOrder,
    InvalidTarget,
    OutOfSequence,
    MissingPrerequisite,
    InsufficientFunds,
    LedgerDuplicate,
    InvalidPrice,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResearchReceipt {
    pub request: ResearchRequest,
    pub status: PurchaseStatus,
    /// Zero on repeat/no-op/rejection. Only Ledger.buy actually books money.
    pub charged: f64,
    pub resulting_rank: u8,
    pub factor: f64,
    pub replayed: bool,
}
#[derive(Clone, Debug)]
struct LastOrder {
    request: ResearchRequest,
    result: ResearchReceipt,
}

/// The versioned save/snapshot branch for E114; exact rules equality is
/// checked against the *host's stored* CampaignSettings, not today's TOML
/// nor a guest-local file. No wallet or ephemeral connection sequence here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResearchSnapshot {
    pub schema_version: u32,
    pub tree_version: u32,
    pub profile_id: String,
    pub rules: ResearchSettings,
    pub levels: [u8; 5],
}
#[derive(Resource, Clone, Debug)]
pub struct ResearchState {
    profile_id: String,
    rules: ResearchSettings,
    levels: [u8; 5],
    // One cached result per active player's research sequence. Ledger keeps
    // the global cross-subsystem paid-order guard, including Shop. Reset this
    // transient guard together with Ledger's per-player connection guard.
    last: BTreeMap<PlayerId, LastOrder>,
}
impl ResearchState {
    pub fn from_frozen(config: &CampaignSettings) -> Result<Self, String> {
        config.validate()?;
        topological_order(&topology())?;
        Ok(Self {
            profile_id: config.profil_id.clone(),
            rules: config.forschung.clone(),
            levels: [0; 5],
            last: BTreeMap::new(),
        })
    }
    pub fn restore(frozen: &CampaignSettings, snapshot: ResearchSnapshot) -> Result<Self, String> {
        let mut state = Self::from_frozen(frozen)?;
        if snapshot.schema_version != SNAPSHOT_VERSION || snapshot.tree_version != TREE_VERSION {
            return Err("Unsupported research snapshot/tree version".into());
        }
        if snapshot.profile_id != state.profile_id || snapshot.rules != state.rules {
            return Err(
                "Research snapshot does not match frozen campaign price/effect contract".into(),
            );
        }
        validate_levels(snapshot.levels)?;
        state.levels = snapshot.levels;
        Ok(state)
    }
    pub fn snapshot(&self) -> ResearchSnapshot {
        ResearchSnapshot {
            schema_version: SNAPSHOT_VERSION,
            tree_version: TREE_VERSION,
            profile_id: self.profile_id.clone(),
            rules: self.rules.clone(),
            levels: self.levels,
        }
    }
    pub fn rank(&self, t: ResearchTrack) -> u8 {
        self.levels[t.index()]
    }
    pub fn owns(&self, node: ResearchNode) -> bool {
        node.valid() && self.rank(node.track) >= node.level
    }
    pub fn factor(&self, t: ResearchTrack) -> f64 {
        t.curve(&self.rules)
            .effect(self.rank(t))
            .expect("validated research rank and curve")
    }
    /// One authoritative typed, frozen E128 resource-yield rank. The economy
    /// sidecar never trusts a bare caller-selected multiplier or local TOML.
    pub(crate) fn confirmed_geology_rank(
        &self,
        frozen: &CampaignSettings,
    ) -> Result<super::geology_income::GeologyRank, String> {
        if self.profile_id != frozen.profil_id || self.rules != frozen.forschung {
            return Err("E128 geology research does not match frozen campaign".into());
        }
        let level = self.rank(ResearchTrack::Geology);
        let factor = frozen
            .forschung
            .geologie
            .effect(level)
            .ok_or("E128 unknown geology rank")?;
        if !factor.is_finite() || factor < 1. || (level == 0 && factor != 1.) {
            return Err("E128 invalid frozen geology factor".into());
        }
        Ok(super::geology_income::GeologyRank { level, factor })
    }
    pub fn effects(&self) -> ResearchEffects {
        use ResearchTrack::*;
        let geo = self.factor(Geology);
        let mech = self.factor(Engineering);
        ResearchEffects {
            normal_heat: self.factor(Thermodynamics),
            scanner_range: geo,
            resource_yield: geo,
            machine_storage_capacity: mech,
            machine_drive_efficiency: mech,
            autonomous_route_efficiency: self.factor(Robotics),
            plasma_process: self.factor(Plasma),
        }
    }
    /// Exact pre-buy preview also for locked/future ranks. It is not a
    /// reservation: the host recalculates immediately before paying.
    pub fn quote(&self, ledger: &Ledger, node: ResearchNode) -> ResearchQuote {
        let current_rank = self.rank(node.track);
        let current_factor = self.factor(node.track);
        let Some(prerequisites) = prerequisites(node) else {
            return ResearchQuote {
                node,
                status: QuoteStatus::InvalidTarget,
                current_rank,
                current_factor,
                price: None,
                target_factor: None,
                prerequisites: Vec::new(),
                missing: Vec::new(),
            };
        };
        let curve = node.track.curve(&self.rules);
        let price = curve.upgrade_price(node.level - 1);
        let target_factor = curve.effect(node.level);
        let missing = prerequisites
            .iter()
            .copied()
            .filter(|n| !self.owns(*n))
            .collect::<Vec<_>>();
        let status = if self.owns(node) {
            QuoteStatus::AlreadyOwned
        } else if node.level != current_rank + 1 {
            QuoteStatus::OutOfSequence
        } else if !missing.is_empty() {
            QuoteStatus::MissingPrerequisite
        } else if price.is_some_and(|cost| ledger.affordability(cost).is_ok()) {
            QuoteStatus::Ready
        } else {
            QuoteStatus::InsufficientFunds
        };
        ResearchQuote {
            node,
            status,
            current_rank,
            current_factor,
            price,
            target_factor,
            prerequisites,
            missing,
        }
    }
    fn receipt(
        &self,
        request: ResearchRequest,
        status: PurchaseStatus,
        charged: f64,
        replayed: bool,
    ) -> ResearchReceipt {
        ResearchReceipt {
            request,
            status,
            charged,
            resulting_rank: self.rank(request.target.track),
            factor: self.factor(request.target.track),
            replayed,
        }
    }
    pub fn forget_player_orders(&mut self, player: PlayerId) {
        self.last.remove(&player);
    }
    /// Central authority passes a real connected player and normal order ID.
    /// The caller processes simultaneous queue entries serially in the fixed
    /// host schedule; this function never processes a Guest-side UI click.
    pub fn purchase(
        &mut self,
        ledger: &mut Ledger,
        role: Role,
        players: &Players,
        request: ResearchRequest,
    ) -> ResearchReceipt {
        let player = request.order.player;
        if role == Role::Guest
            || !matches!(player, PlayerId::HOST | PlayerId::GUEST)
            || (role == Role::Solo && player != PlayerId::HOST)
            || !players.get(player).is_some_and(|p| p.connected)
        {
            return self.receipt(request, PurchaseStatus::Unauthorized, 0., false);
        }
        if request.order.seq == 0 {
            return self.receipt(request, PurchaseStatus::InvalidSequence, 0., false);
        }
        if let Some(last) = self.last.get(&player) {
            if request == last.request {
                let mut result = last.result;
                result.replayed = true;
                result.charged = 0.;
                result.resulting_rank = self.rank(request.target.track);
                result.factor = self.factor(request.target.track);
                return result;
            }
            if request.order.seq <= last.request.order.seq {
                return self.receipt(request, PurchaseStatus::StaleOrder, 0., false);
            }
        }
        let quote = self.quote(ledger, request.target);
        let (status, charged) = match quote.status {
            QuoteStatus::InvalidTarget => (PurchaseStatus::InvalidTarget, 0.),
            QuoteStatus::AlreadyOwned => (PurchaseStatus::AlreadyOwned, 0.),
            QuoteStatus::OutOfSequence => (PurchaseStatus::OutOfSequence, 0.),
            QuoteStatus::MissingPrerequisite => (PurchaseStatus::MissingPrerequisite, 0.),
            QuoteStatus::InsufficientFunds => (PurchaseStatus::InsufficientFunds, 0.),
            QuoteStatus::Ready => {
                let price = quote.price.expect("validated frozen next-stage quote");
                match ledger.buy(request.order, price) {
                    Ok(()) => {
                        // All fallible validations occurred before the only
                        // wallet commit. Setting this one byte is infallible.
                        self.levels[request.target.track.index()] = request.target.level;
                        (PurchaseStatus::Purchased, price)
                    }
                    Err(BuyError::Duplicate) => (PurchaseStatus::LedgerDuplicate, 0.),
                    Err(BuyError::NotEnoughMoney) => (PurchaseStatus::InsufficientFunds, 0.),
                    Err(BuyError::InvalidPrice) => (PurchaseStatus::InvalidPrice, 0.),
                }
            }
        };
        let result = self.receipt(request, status, charged, false);
        self.last.insert(player, LastOrder { request, result });
        result
    }
}

/// Local UI identity is separate from network order sequence. The session
/// Outbox assigns a normal global order on the next FixedUpdate; only that
/// exact order and target can settle this token. No client-side purchase.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResearchPurchaseIntent {
    pub target: ResearchNode,
    pub epoch: u64,
    pub token: u64,
}
struct PendingLocal {
    local: crate::session::LocalPurchaseToken,
    target: ResearchNode,
}
#[derive(Default, Resource)]
pub struct ResearchPurchaseOutcomes {
    epoch: Option<u64>,
    pending: BTreeMap<u64, PendingLocal>,
    completed: BTreeMap<u64, ResearchReceipt>,
}
impl ResearchPurchaseOutcomes {
    pub fn get(&self, token: u64, epoch: u64) -> Option<&ResearchReceipt> {
        (self.epoch == Some(epoch))
            .then(|| self.completed.get(&token))
            .flatten()
    }
    pub fn take(&mut self, token: u64, epoch: u64) -> Option<ResearchReceipt> {
        (self.epoch == Some(epoch))
            .then(|| self.completed.remove(&token))
            .flatten()
    }
}
const MAX_RECENT_PER_PLAYER: usize = 64;
const MAX_LOCAL_PENDING: usize = 32;
const MAX_REPLICA_BYTES: usize = 64 * 1024;
const RESEARCH_WIRE_PREFIX: &str = "__campaign_research_";
const RESEARCH_WIRE_KEY: &str = "__campaign_research_v1";
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct ResearchFeedback(BTreeMap<OrderId, ResearchReceipt>);
impl ResearchFeedback {
    fn add(&mut self, receipt: ResearchReceipt) {
        let player = receipt.request.order.player;
        let order = receipt.request.order;
        if self.0.contains_key(&order) {
            return;
        }
        self.0.insert(order, receipt);
        while self.0.keys().filter(|o| o.player == player).count() > MAX_RECENT_PER_PLAYER {
            let oldest = self.0.keys().find(|o| o.player == player).copied().unwrap();
            self.0.remove(&oldest);
        }
    }
    pub(crate) fn forget_player(&mut self, player: PlayerId) {
        self.0.retain(|order, _| order.player != player);
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct ResearchReplica {
    snapshot: ResearchSnapshot,
    receipts: Vec<ResearchReceipt>,
}
impl ResearchState {
    pub(crate) fn encode_snapshot(&self) -> Result<Vec<u8>, String> {
        let bytes = postcard::to_stdvec(&self.snapshot()).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_REPLICA_BYTES {
            return Err("Forschungsstand zu gross".into());
        }
        Ok(bytes)
    }
    pub(crate) fn decode_snapshot(config: &CampaignSettings, bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_REPLICA_BYTES {
            return Err("Forschungsstand zu gross".into());
        }
        let (snapshot, rest) =
            postcard::take_from_bytes::<ResearchSnapshot>(bytes).map_err(|e| e.to_string())?;
        if !rest.is_empty() {
            return Err("Ueberzaehlige Forschungsdaten".into());
        }
        Self::restore(config, snapshot)
    }
}
/// Separate optional extension of typed volume traffic. The normal state
/// registry and V1-V4 file bodies remain byte-identical. No optional blob on
/// an ordinary round. Unknown extension versions fail closed on the guest.
pub(crate) fn replica_blob(world: &World) -> Option<crate::session::types::StateBlob> {
    world.get_resource::<crate::session::FrozenCampaignProfile>()?;
    let state = world.get_resource::<ResearchState>()?;
    let receipts = world
        .get_resource::<ResearchFeedback>()
        .map_or_else(Vec::new, |f| f.0.values().copied().collect());
    let body = ResearchReplica {
        snapshot: state.snapshot(),
        receipts,
    };
    let data = postcard::to_stdvec(&body).expect("bounded validated campaign research state");
    assert!(data.len() <= MAX_REPLICA_BYTES);
    Some(crate::session::types::StateBlob {
        key: RESEARCH_WIRE_KEY.into(),
        data,
    })
}
fn decode_replica(
    config: &CampaignSettings,
    data: &[u8],
) -> Result<(ResearchState, ResearchFeedback), String> {
    if data.len() > MAX_REPLICA_BYTES {
        return Err("Forschungsreplikat zu gross".into());
    }
    let (replica, rest) =
        postcard::take_from_bytes::<ResearchReplica>(data).map_err(|e| e.to_string())?;
    if !rest.is_empty() || replica.receipts.len() > MAX_RECENT_PER_PLAYER * 2 {
        return Err("Ungueltige Forschungsbelege".into());
    }
    let state = ResearchState::restore(config, replica.snapshot)?;
    let mut feedback = ResearchFeedback::default();
    for r in replica.receipts {
        let o = r.request.order;
        let target = r.request.target;
        let curve = target.track.curve(&state.rules);
        if !matches!(o.player, PlayerId::HOST | PlayerId::GUEST)
            || o.seq == 0
            || feedback.0.contains_key(&o)
            || r.resulting_rank > state.rank(target.track)
            || curve.effect(r.resulting_rank).map(f64::to_bits) != Some(r.factor.to_bits())
            || !r.charged.is_finite()
            || r.charged < 0.
            || (r.status == PurchaseStatus::Purchased
                && (!target.valid()
                    || r.resulting_rank < target.level
                    || (!r.replayed
                        && curve.upgrade_price(target.level - 1).map(f64::to_bits)
                            != Some(r.charged.to_bits()))))
            || ((r.status != PurchaseStatus::Purchased || r.replayed) && r.charged != 0.)
            || (r.status == PurchaseStatus::AlreadyOwned && !state.owns(target))
            || feedback.0.keys().filter(|a| a.player == o.player).count() >= MAX_RECENT_PER_PLAYER
        {
            return Err("Ungueltiger Forschungsbeleg".into());
        }
        feedback.0.insert(o, r);
    }
    Ok((state, feedback))
}
pub(crate) fn take_replica(
    blobs: &mut Vec<crate::session::types::StateBlob>,
    config: Option<&CampaignSettings>,
    previous: Option<&ResearchState>,
) -> Result<Option<(ResearchState, ResearchFeedback)>, String> {
    let entries = blobs
        .iter()
        .enumerate()
        .filter(|(_, b)| b.key.starts_with(RESEARCH_WIRE_PREFIX))
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    match entries.as_slice() {
        [] => Ok(None),
        [i] if blobs[*i].key == RESEARCH_WIRE_KEY => {
            let config = config.ok_or("Forschungsreplikat ohne gueltiges Kampagnenprofil")?;
            let (state, feedback) = decode_replica(config, &blobs[*i].data)?;
            if previous.is_some_and(|old| {
                state
                    .levels
                    .iter()
                    .zip(old.levels)
                    .any(|(new, old)| *new < old)
            }) {
                return Err("Delta setzt Forschungsstufe zurueck".into());
            }
            blobs.remove(*i);
            Ok(Some((state, feedback)))
        }
        _ => Err("Unbekannte oder doppelte Forschungsreplikation".into()),
    }
}
/// Called only by the actual authority Systems set. Existing Shop and every
/// other spending feature share the very same ledger and order sequence.
pub(crate) fn apply_actions(
    role: Res<Role>,
    players: Res<Players>,
    actions: Res<crate::session::TickActions>,
    state: Option<ResMut<ResearchState>>,
    ledger: Option<ResMut<Ledger>>,
    mut feedback: ResMut<ResearchFeedback>,
) {
    let (Some(mut state), Some(mut ledger)) = (state, ledger) else {
        return;
    };
    if *role == Role::Guest {
        return;
    }
    for action in &actions.0 {
        if let crate::session::types::ActionKind::ResearchPurchase { target } = action.kind {
            let result = state.purchase(
                &mut ledger,
                *role,
                &players,
                ResearchRequest {
                    order: action.order(),
                    target,
                },
            );
            // Synthetic zero orders and unknown/disconnected senders never
            // create a wire receipt. Actual authenticated client requests do.
            if action.seq > 0
                && matches!(action.player, PlayerId::HOST | PlayerId::GUEST)
                && result.status != PurchaseStatus::Unauthorized
            {
                feedback.add(result);
            }
        }
    }
}
/// Local UI adapter; outcome resource is intentionally neither persistent nor
/// replicated. Confirmations are resolved from authority receipts only.
pub(crate) fn local_ui(
    mut intents: MessageReader<ResearchPurchaseIntent>,
    mut out: ResMut<crate::session::Outbox>,
    role: Res<Role>,
    local: Res<crate::session::LocalPlayer>,
    epoch: Res<crate::session::SnapshotEpoch>,
    state: Option<Res<ResearchState>>,
    game: Res<State<crate::session::GameState>>,
    profile: Option<Res<crate::session::FrozenCampaignProfile>>,
    ledger: Option<Res<Ledger>>,
    status: Option<Res<crate::net::sync::NetStatus>>,
    feedback: Res<ResearchFeedback>,
    mut outcomes: ResMut<ResearchPurchaseOutcomes>,
) {
    if outcomes.epoch != Some(epoch.0) {
        for p in outcomes.pending.values() {
            out.finish_purchase(p.local);
        }
        outcomes.pending.clear();
        outcomes.completed.clear();
        outcomes.epoch = Some(epoch.0);
    }
    let ready = state.is_some()
        && profile.is_some()
        && ledger.is_some()
        && *game.get() == crate::session::GameState::Playing
        && (*role != Role::Guest
            || status.is_some_and(|s| *s == crate::net::sync::NetStatus::Connected));
    for request in intents.read() {
        if !ready
            || request.epoch != epoch.0
            || outcomes.pending.len() >= MAX_LOCAL_PENDING
            || outcomes.completed.contains_key(&request.token)
            || outcomes.pending.contains_key(&request.token)
        {
            continue;
        }
        if let Some(token) = out.push_purchase(
            crate::session::types::ActionKind::ResearchPurchase {
                target: request.target,
            },
            epoch.0,
            local.0,
            *role,
        ) {
            outcomes.pending.insert(
                request.token,
                PendingLocal {
                    local: token,
                    target: request.target,
                },
            );
        }
    }
    let resolved = outcomes
        .pending
        .iter()
        .filter_map(|(&token, p)| {
            let action = out.purchase_action(p.local)?;
            let receipt = feedback.0.get(&action.order())?;
            (receipt.request.target == p.target).then_some((token, *receipt))
        })
        .collect::<Vec<_>>();
    for (token, r) in resolved {
        if let Some(p) = outcomes.pending.remove(&token) {
            out.finish_purchase(p.local);
        }
        outcomes.completed.insert(token, r);
    }
    while outcomes.completed.len() > MAX_RECENT_PER_PLAYER {
        outcomes.completed.pop_first();
    }
}

/// Consumer fixtures buy every requested rank through the actual shared
/// wallet and validated prerequisite logic, not fabricated rank bytes.
#[cfg(test)]
pub(crate) fn fixture_research(nodes: &[ResearchNode]) -> ResearchState {
    use crate::session::types::PlayerPose;
    use bevy::math::DVec3;
    let profile = CampaignSettings::parse_fragment(include_str!(
        "../../assets/campaign-profiles/playtest_kompakt.toml"
    ))
    .unwrap();
    let mut ledger = Ledger::default();
    ledger.money = 10_000.;
    let mut players = Players::default();
    players.join(
        PlayerId::HOST,
        PlayerPose {
            pos: DVec3::Y,
            look: DVec3::Z,
        },
    );
    let mut state = ResearchState::from_frozen(&profile).unwrap();
    for (i, &target) in nodes.iter().enumerate() {
        let receipt = state.purchase(
            &mut ledger,
            Role::Host,
            &players,
            ResearchRequest {
                order: OrderId {
                    player: PlayerId::HOST,
                    seq: i as u32 + 1,
                },
                target,
            },
        );
        assert_eq!(receipt.status, PurchaseStatus::Purchased);
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::Balancing,
        economy::ledger::LedgerPlugin,
        game::home_base::spawn_for,
        session::{self, RoundInfo, SessionPlugin},
    };
    use bevy::{prelude::*, state::app::StatesPlugin};
    fn config(compact: bool) -> CampaignSettings {
        CampaignSettings::parse_fragment(if compact {
            include_str!("../../assets/campaign-profiles/playtest_kompakt.toml")
        } else {
            include_str!("../../assets/campaign-profiles/standard.toml")
        })
        .unwrap()
    }
    /// Canonical RoundSetup creates the team wallet. Test-only starting
    /// funding is part of the actual initial Balancing, never Ledger.money
    /// mutation and never part of normal game settings.
    fn authority(seed: u64, budget: f64) -> (Ledger, Players) {
        let (mut b, _) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        b.welt.radius_m = 100.;
        b.welt.hex_ziel_m2 = 100.;
        b.wirtschaft.startgeld = budget + b.werkzeuge["atem"].preis;
        b.validate().unwrap();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, SessionPlugin, LedgerPlugin));
        let w = app.world_mut();
        session::begin_session(w, Role::Host, PlayerId::HOST, b, seed);
        assert_eq!(w.resource::<RoundInfo>().seed, seed);
        let host = spawn_for(w, PlayerId::HOST);
        let guest = spawn_for(w, PlayerId::GUEST);
        w.resource_mut::<Players>().join(PlayerId::HOST, host);
        w.resource_mut::<Players>().join(PlayerId::GUEST, guest);
        (
            w.remove_resource::<Ledger>().unwrap(),
            w.remove_resource::<Players>().unwrap(),
        )
    }
    fn request(player: PlayerId, seq: u32, track: ResearchTrack, level: u8) -> ResearchRequest {
        ResearchRequest {
            order: OrderId { player, seq },
            target: ResearchNode::new(track, level),
        }
    }
    #[test]
    fn e128_bad_wire_versions_and_receipts_rejected_before_install() {
        let c = config(true);
        let mut world = World::new();
        world.insert_resource(crate::session::FrozenCampaignProfile::freeze(c.clone()).unwrap());
        let (mut ledger, players) = authority(42, 5000.);
        let mut state = ResearchState::from_frozen(&c).unwrap();
        let req = request(PlayerId::HOST, 1, ResearchTrack::Thermodynamics, 1);
        let r = state.purchase(&mut ledger, Role::Host, &players, req);
        let mut feedback = ResearchFeedback::default();
        feedback.add(r);
        // A stale/duplicate order cannot replace the original exact receipt.
        let mut stale = r;
        stale.status = PurchaseStatus::StaleOrder;
        stale.charged = 0.;
        feedback.add(stale);
        assert_eq!(feedback.0[&req.order], r);
        world.insert_resource(feedback);
        world.insert_resource(state.clone());
        let blob = replica_blob(&world).unwrap();
        assert!(take_replica(&mut vec![blob.clone()], None, None).is_err());
        assert!(take_replica(&mut vec![blob.clone(), blob.clone()], Some(&c), None).is_err());
        let mut unknown = blob.clone();
        unknown.key = "__campaign_research_v99".into();
        assert!(take_replica(&mut vec![unknown], Some(&c), None).is_err());
        let mut decoded = postcard::from_bytes::<ResearchReplica>(&blob.data).unwrap();
        decoded.receipts[0].charged += 1.;
        let mut invalid = blob.clone();
        invalid.data = postcard::to_stdvec(&decoded).unwrap();
        assert!(take_replica(&mut vec![invalid], Some(&c), None).is_err());
        let mut trailing = blob.clone();
        trailing.data.push(0);
        assert!(take_replica(&mut vec![trailing], Some(&c), None).is_err());
        let (got, f) = take_replica(&mut vec![blob], Some(&c), None)
            .unwrap()
            .unwrap();
        assert_eq!(got.snapshot(), state.snapshot());
        assert_eq!(f.0[&req.order], r);
        let empty = ResearchState::from_frozen(&c).unwrap();
        world.insert_resource(empty);
        world.insert_resource(ResearchFeedback::default());
        assert!(
            take_replica(
                &mut vec![replica_blob(&world).unwrap()],
                Some(&c),
                Some(&state)
            )
            .is_err()
        );
        world.remove_resource::<crate::session::FrozenCampaignProfile>();
        assert!(replica_blob(&world).is_none());
    }

    #[test]
    fn e128_two_specializations_same_seed_actual_wallet_and_exact_factors() {
        use ResearchTrack::*;
        let c = config(false);
        for track in [Thermodynamics, Geology] {
            let (mut ledger, players) = authority(42, 5000.);
            let mut research = ResearchState::from_frozen(&c).unwrap();
            let start = ledger.money;
            let mut costs = 0.;
            for rank in [1, 2] {
                let req = request(PlayerId::HOST, u32::from(rank), track, rank);
                let quote = research.quote(&ledger, req.target);
                assert_eq!(quote.status, QuoteStatus::Ready);
                let cost = track.curve(&c.forschung).upgrade_price(rank - 1).unwrap();
                assert_eq!(quote.price, Some(cost));
                costs += cost;
                let receipt = research.purchase(&mut ledger, Role::Host, &players, req);
                assert_eq!(receipt.status, PurchaseStatus::Purchased);
                assert_eq!(receipt.charged.to_bits(), cost.to_bits());
                assert_eq!(
                    receipt.factor.to_bits(),
                    track.curve(&c.forschung).effect(rank).unwrap().to_bits()
                );
            }
            assert_eq!(ledger.money.to_bits(), (start - costs).to_bits());
            assert_eq!(ledger.earned, 0.);
            assert_eq!(ledger.completed, 0);
            let e = research.effects();
            assert_eq!(research.rank(track), 2);
            assert_eq!(
                e.normal_heat,
                if track == Thermodynamics { 1.17 } else { 1. }
            );
            assert_eq!(e.scanner_range, if track == Geology { 1.17 } else { 1. });
            assert_eq!(e.resource_yield, e.scanner_range);
            assert_eq!(e.machine_storage_capacity, 1.);
            assert_eq!(e.machine_drive_efficiency, 1.);
            assert_eq!(e.autonomous_route_efficiency, 1.);
            assert_eq!(e.plasma_process, 1.);
            println!(
                "E128 seed=42 profile={} specialization={} paid={} remaining={} factor={}",
                c.profil_id,
                track.key(),
                costs,
                ledger.money,
                research.factor(track)
            );
        }
    }
    #[test]
    fn e128_same_rank_race_retry_stale_quote_and_cross_category_ledger_guard() {
        use ResearchTrack::*;
        let c = config(false);
        let (mut ledger, players) = authority(42, 5000.);
        let mut research = ResearchState::from_frozen(&c).unwrap();
        let a = request(PlayerId::HOST, 1, Thermodynamics, 1);
        let b = request(PlayerId::GUEST, 1, Thermodynamics, 1);
        assert_eq!(
            research.quote(&ledger, a.target).price,
            research.quote(&ledger, b.target).price
        );
        let start = ledger.money;
        let first = research.purchase(&mut ledger, Role::Host, &players, a);
        let second = research.purchase(&mut ledger, Role::Host, &players, b);
        assert_eq!(first.status, PurchaseStatus::Purchased);
        assert_eq!(second.status, PurchaseStatus::AlreadyOwned);
        assert_eq!(second.charged, 0.);
        assert_eq!(ledger.money, start - first.charged);
        let retry = research.purchase(&mut ledger, Role::Host, &players, a);
        assert!(retry.replayed);
        assert_eq!(retry.charged, 0.);
        assert_eq!(research.rank(Thermodynamics), 1);
        let altered = request(PlayerId::HOST, 1, Geology, 1);
        assert_eq!(
            research
                .purchase(&mut ledger, Role::Host, &players, altered)
                .status,
            PurchaseStatus::StaleOrder
        );
        assert_eq!(ledger.buy(a.order, 1.), Err(BuyError::Duplicate));
        let reserved = request(PlayerId::HOST, 2, Geology, 1);
        ledger.buy(reserved.order, 1.).unwrap(); // normal other subsystem booking
        let after = ledger.money;
        assert_eq!(
            research
                .purchase(&mut ledger, Role::Host, &players, reserved)
                .status,
            PurchaseStatus::LedgerDuplicate
        );
        assert_eq!(research.rank(Geology), 0);
        assert_eq!(ledger.money, after);
        let skip = request(PlayerId::HOST, 3, Thermodynamics, 3);
        assert_eq!(
            research
                .purchase(&mut ledger, Role::Host, &players, skip)
                .status,
            PurchaseStatus::OutOfSequence
        );
        assert_eq!(ledger.money, after);
    }
    #[test]
    fn e128_authority_locked_insufficient_and_invalid_never_mutate() {
        use ResearchTrack::*;
        let c = config(false);
        let (mut ledger, mut players) = authority(42, 100.);
        let mut research = ResearchState::from_frozen(&c).unwrap();
        let initial = research.snapshot();
        let money = ledger.money;
        let host = request(PlayerId::HOST, 1, Thermodynamics, 1);
        assert_eq!(
            research
                .purchase(&mut ledger, Role::Guest, &players, host)
                .status,
            PurchaseStatus::Unauthorized
        );
        let guest = request(PlayerId::GUEST, 1, Geology, 1);
        assert_eq!(
            research
                .purchase(&mut ledger, Role::Solo, &players, guest)
                .status,
            PurchaseStatus::Unauthorized
        );
        players.get_mut(PlayerId::GUEST).unwrap().connected = false;
        assert_eq!(
            research
                .purchase(&mut ledger, Role::Host, &players, guest)
                .status,
            PurchaseStatus::Unauthorized
        );
        assert_eq!(
            research
                .purchase(&mut ledger, Role::Host, &players, host)
                .status,
            PurchaseStatus::InsufficientFunds
        );
        let p = request(PlayerId::HOST, 2, Plasma, 1);
        let q = research.quote(&ledger, p.target);
        assert_eq!(
            q.missing,
            vec![
                ResearchNode::new(Thermodynamics, 1),
                ResearchNode::new(Geology, 1)
            ]
        );
        assert_eq!(
            research
                .purchase(&mut ledger, Role::Host, &players, p)
                .status,
            PurchaseStatus::MissingPrerequisite
        );
        let invalid = request(PlayerId::HOST, 3, Engineering, 4);
        assert_eq!(
            research
                .purchase(&mut ledger, Role::Host, &players, invalid)
                .status,
            PurchaseStatus::InvalidTarget
        );
        assert_eq!(research.snapshot(), initial);
        assert_eq!(ledger.money, money);
    }
    #[test]
    fn e128_no_cycles_all_optional_nodes_finitely_priced_and_reachable() {
        use ResearchTrack::*;
        let mut cycle = topology();
        cycle
            .get_mut(&ResearchNode::new(Thermodynamics, 1))
            .unwrap()
            .push(ResearchNode::new(Thermodynamics, 2));
        assert!(topological_order(&cycle).unwrap_err().contains("cycle"));
        let order = topological_order(&topology()).unwrap();
        assert_eq!(order.len(), 15);
        for compact in [false, true] {
            let c = config(compact);
            let cost: f64 = order
                .iter()
                .map(|n| {
                    n.track
                        .curve(&c.forschung)
                        .upgrade_price(n.level - 1)
                        .unwrap()
                })
                .sum();
            assert!(cost.is_finite() && cost > 0.);
            let (mut ledger, players) = authority(7, cost + 1.);
            let mut state = ResearchState::from_frozen(&c).unwrap();
            for (i, n) in order.iter().enumerate() {
                assert_eq!(state.quote(&ledger, *n).status, QuoteStatus::Ready);
                let r = state.purchase(
                    &mut ledger,
                    Role::Host,
                    &players,
                    request(PlayerId::HOST, i as u32 + 1, n.track, n.level),
                );
                assert_eq!(r.status, PurchaseStatus::Purchased);
            }
            assert!(ResearchTrack::ALL.into_iter().all(|t| state.rank(t) == 3));
            assert!((ledger.money - 1.).abs() < 1e-8);
            println!(
                "E128 profile {} all 15 optional nodes total {cost}",
                c.profil_id
            );
        }
    }
    #[test]
    fn e128_snapshot_exact_contract_and_rejoin_sequence_reset() {
        use ResearchTrack::*;
        let c = config(false);
        let (mut ledger, players) = authority(42, 5000.);
        let mut s = ResearchState::from_frozen(&c).unwrap();
        let bought = request(PlayerId::GUEST, 88, Thermodynamics, 1);
        assert_eq!(
            s.purchase(&mut ledger, Role::Host, &players, bought).status,
            PurchaseStatus::Purchased
        );
        let snapshot = s.snapshot();
        let bytes = postcard::to_stdvec(&snapshot).unwrap();
        let decoded = postcard::from_bytes::<ResearchSnapshot>(&bytes).unwrap();
        assert_eq!(decoded, snapshot);
        let mut restored = ResearchState::restore(&c, decoded).unwrap();
        assert_eq!(restored.snapshot(), snapshot);
        assert_eq!(s.effects(), restored.effects());
        // Actual connection adapter resets both transient order scopes;
        // rank and wallet aren't reset. New guest seq 1 is legitimate.
        restored.forget_player_orders(PlayerId::GUEST);
        ledger.forget_orders(PlayerId::GUEST);
        let next = request(PlayerId::GUEST, 1, Thermodynamics, 2);
        assert_eq!(
            restored
                .purchase(&mut ledger, Role::Host, &players, next)
                .status,
            PurchaseStatus::Purchased
        );
        assert!(ResearchState::restore(&config(true), snapshot.clone()).is_err());
        let mut invalid = snapshot.clone();
        invalid.levels[Plasma.index()] = 1;
        assert!(ResearchState::restore(&c, invalid).is_err());
        let mut invalid = snapshot.clone();
        invalid.levels[Geology.index()] = 4;
        assert!(ResearchState::restore(&c, invalid).is_err());
        let mut invalid = snapshot;
        invalid.schema_version += 1;
        assert!(ResearchState::restore(&c, invalid).is_err());
    }
}
