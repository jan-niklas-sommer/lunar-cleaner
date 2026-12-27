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
use bevy::prelude::Resource;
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
