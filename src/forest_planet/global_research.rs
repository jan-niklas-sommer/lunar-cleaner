//! E269 ForestSurfaceV1 optional team research. E128 topology and E113
//! frozen price/effect contract, not the archived volume runtime. No second
//! wallet, base ForestTool mutation, orbit/industry unlock gate or guest buy.
use crate::{replica::WorldIdentity, save::ForestWorldIdentity};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const RESEARCH_SCHEMA: u16 = 1;
pub const TREE_VERSION: u16 = 1;
const LEVELS: u8 = 3;
const MAX_PURCHASES: usize = 15;
pub const MAX_RESEARCH_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum ResearchTrack { Thermodynamics, Geology, Engineering, Robotics, Plasma }
impl ResearchTrack {
    pub const ALL: [Self; 5] = [
        Self::Thermodynamics, Self::Geology, Self::Engineering, Self::Robotics, Self::Plasma,
    ];
    pub fn index(self) -> usize { self as usize }
    pub const fn key(self) -> &'static str {
        match self {
            Self::Thermodynamics => "thermodynamik",
            Self::Geology => "geologie",
            Self::Engineering => "maschinenbau",
            Self::Robotics => "robotik",
            Self::Plasma => "plasmatechnologie",
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct ResearchNode { pub track: ResearchTrack, pub level: u8 }
impl ResearchNode {
    pub const fn new(track: ResearchTrack, level: u8) -> Self { Self { track, level } }
    fn valid(self) -> bool { (1..=LEVELS).contains(&self.level) }
}
pub fn all_nodes() -> impl Iterator<Item=ResearchNode> {
    ResearchTrack::ALL.into_iter().flat_map(|t| (1..=LEVELS).map(move |l| ResearchNode::new(t,l)))
}
/// Exact optional E128 TREE_VERSION=1 graph; this is not a new progression
/// gate for restoring villages, and has no former planet-2/orbit prerequisite.
pub fn prerequisites(node: ResearchNode) -> Option<Vec<ResearchNode>> {
    use ResearchTrack::*;
    if !node.valid() { return None; }
    let n=ResearchNode::new;
    let mut p=Vec::with_capacity(3);
    if node.level>1 { p.push(n(node.track,node.level-1)); }
    match (node.track,node.level) {
        (Engineering,2) => p.push(n(Thermodynamics,1)),
        (Engineering,3) => p.push(n(Geology,1)),
        (Robotics,1) => p.push(n(Engineering,1)),
        (Robotics,2) => p.push(n(Engineering,2)),
        (Robotics,3) => p.push(n(Thermodynamics,2)),
        (Plasma,1) => { p.push(n(Thermodynamics,1)); p.push(n(Geology,1)); },
        (Plasma,2) => { p.push(n(Thermodynamics,2)); p.push(n(Geology,2)); },
        (Plasma,3) => { p.push(n(Thermodynamics,3)); p.push(n(Engineering,2)); },
        _=>{}
    }
    Some(p)
}
fn topology_valid() -> bool {
    let nodes=all_nodes().collect::<BTreeSet<_>>();
    let mut accepted=BTreeSet::new();
    while accepted.len()<nodes.len() {
        let ready=nodes.iter().find(|node| {
            !accepted.contains(*node)
                && prerequisites(**node).is_some_and(|p| p.iter().all(|n| accepted.contains(n)))
        }).copied();
        let Some(node)=ready else { return false; };
        accepted.insert(node);
    }
    accepted.len()==MAX_PURCHASES
}

/// Same fields and arithmetic as E113 PurchaseCurve, deliberately parsed from
/// the actual frozen campaign block without importing legacy volume physics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PurchaseCurve {
    basis_preis: f64,
    preisfaktoren: [f64;3],
    wirkungsfaktoren: [f64;4],
}
impl PurchaseCurve {
    fn price(&self, rank: u8) -> Option<f64> {
        self.preisfaktoren.get(usize::from(rank)).map(|&f| self.basis_preis*f)
            .filter(|v| v.is_finite() && *v>0.0)
    }
    fn factor(&self, rank: u8) -> f64 { self.wirkungsfaktoren[usize::from(rank)] }
    fn valid(&self) -> bool {
        let increasing=|a:&[f64]| a.iter().all(|v| v.is_finite() && *v>0.0)
            && a.windows(2).all(|p| p[0]<p[1]);
        self.basis_preis.is_finite() && self.basis_preis>0.0
            && increasing(&self.preisfaktoren) && increasing(&self.wirkungsfaktoren)
            && self.wirkungsfaktoren[0].to_bits()==1.0f64.to_bits()
            && (0..LEVELS).all(|r| self.price(r).is_some())
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResearchCurves {
    thermodynamik: PurchaseCurve,
    geologie: PurchaseCurve,
    maschinenbau: PurchaseCurve,
    robotik: PurchaseCurve,
    plasmatechnologie: PurchaseCurve,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrozenResearchProfile {
    profil_id: String,
    forschung: ResearchCurves,
}
impl FrozenResearchProfile {
    /// Pass the actual selected/frozen E113 source bundle, not a local guest
    /// override or a new guessed fallback. Other campaign keys are unused.
    pub fn from_toml(source:&str)->Result<Self,String> {
        #[derive(Deserialize)]
        struct Config { kampagne: FrozenResearchProfile }
        let cfg:Config=toml::from_str(source).map_err(|e|e.to_string())?;
        cfg.kampagne.validate()?;
        Ok(cfg.kampagne)
    }
    fn curve(&self,t:ResearchTrack)->&PurchaseCurve {
        match t {
            ResearchTrack::Thermodynamics=>&self.forschung.thermodynamik,
            ResearchTrack::Geology=>&self.forschung.geologie,
            ResearchTrack::Engineering=>&self.forschung.maschinenbau,
            ResearchTrack::Robotics=>&self.forschung.robotik,
            ResearchTrack::Plasma=>&self.forschung.plasmatechnologie,
        }
    }
    fn validate(&self)->Result<(),String> {
        if self.profil_id.is_empty() || self.profil_id.len()>128
            || !self.profil_id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c==b'_')
            || !ResearchTrack::ALL.into_iter().all(|t| self.curve(t).valid())
            || !topology_valid()
        {
            return Err("invalid frozen E113 research profile/tree".into());
        }
        Ok(())
    }
    pub fn id(&self)->&str { &self.profil_id }
    /// Immutable outer-authority fingerprint input. Exact frozen terms and
    /// fixed DAG version, never mutable ranks, purchases or modified tools.
    pub fn frozen_identity_bytes(&self)->Result<Vec<u8>,String> {
        self.validate()?;
        postcard::to_stdvec(&(TREE_VERSION,self)).map_err(|e|e.to_string())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HeatFamily { Ordinary, Plasma }
/// The canonical effect producer reads these factors separately. No rank
/// mutation of ForestTool, original equipment catalog or authority profile
/// digest; no dual multiplication for plasma and no archived volume yield.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResearchEffects {
    pub normal_heat: f64,
    pub scanner_range: f64,
    pub machine_storage_capacity: f64,
    pub machine_drive_efficiency: f64,
    pub autonomous_route_efficiency: f64,
    pub plasma_process: f64,
}
impl ResearchEffects {
    pub fn melt_factor(self,family:HeatFamily)->f64 {
        match family { HeatFamily::Ordinary=>self.normal_heat, HeatFamily::Plasma=>self.plasma_process }
    }
    /// Scale only an actual supported game heat offer in m². Caller must
    /// select the real equipped family and apply this ONCE before canonical
    /// reach/budget/receipt validation. Rank zero remains bit-identical.
    pub fn effective_heat_budget(self,family:HeatFamily,base_m2:f64)->Result<f64,String> {
        let factor=self.melt_factor(family);
        if !base_m2.is_finite() || base_m2<0.0 || !factor.is_finite() || factor<1.0 {
            return Err("invalid effective heat offer".into());
        }
        let out=if factor==1.0 || base_m2==0.0 {base_m2} else {base_m2*factor};
        if !out.is_finite() { return Err("effective heat budget overflow".into()); }
        Ok(out)
    }
}

/// Same stable player sequence pair as the existing authenticated OrderId;
/// the outer cross-category ledger remains the globally unique order owner.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct OrderId { pub player:u8, pub seq:u32 }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaidRank {
    pub order:OrderId,
    pub node:ResearchNode,
    pub euros:f64,
}
impl PaidRank {
    fn same(self,other:Self)->bool {
        self.order==other.order && self.node==other.node && self.euros.to_bits()==other.euros.to_bits()
    }
}
/// Exact already-checked rank quote; no network deserializer or public
/// constructor. The canonical external debit owner consumes it once.
pub struct RankDebitQuote(WorldIdentity,Vec<u8>,PaidRank);
impl RankDebitQuote {
    pub fn consume(self)->(WorldIdentity,Vec<u8>,PaidRank) { (self.0,self.1,self.2) }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DebitResult {
    Committed(PaidRank),
    /// Canonical ledger explicitly rejected with NO wallet mutation.
    Rejected,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityMode { NormalSolo, NormalHost, Guest, Sandbox }
impl AuthorityMode {
    fn normal(self)->bool { matches!(self,Self::NormalSolo|Self::NormalHost) }
}
/// Use the actual host's purchase and paid-order receipts. A thrown error is
/// uncertain, so research freezes rather than retrying a possible debit.
pub trait ResearchAuthority {
    fn mode(&self)->AuthorityMode;
    fn world_identity(&self)->WorldIdentity;
    fn forest_identity(&self)->&ForestWorldIdentity;
    fn confirmed_frontier(&self)->u64;
    fn available_team_balance(&self)->f64;
    fn authorize_rank_order(&self,order:OrderId,node:ResearchNode)->bool;
    fn debit_rank_once(&mut self,quote:RankDebitQuote)->Result<DebitResult,String>;
    fn confirmed_rank_order(&self,record:PaidRank)->bool;
    fn confirmed_rank_order_count(&self)->usize;
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuoteStatus { Ready, InvalidTarget, AlreadyOwned, OutOfSequence, MissingPrerequisite, InsufficientFunds }
#[derive(Clone, Debug)]
pub struct ResearchQuote {
    pub node:ResearchNode,
    pub status:QuoteStatus,
    pub price:Option<f64>,
    pub current_factor:f64,
    pub target_factor:Option<f64>,
    pub missing:Vec<ResearchNode>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PurchaseStatus { Purchased, AlreadyConfirmed, StaleOrder, Denied(QuoteStatus), LedgerRejected }
#[derive(Clone, Copy, Debug)]
pub struct ResearchReceipt {
    pub status:PurchaseStatus,
    pub node:ResearchNode,
    pub charged:f64,
    pub rank:u8,
}

#[derive(Serialize,Deserialize)]
struct ResearchSnapshot {
    schema:u16,
    tree_version:u16,
    world:WorldIdentity,
    forest:ForestWorldIdentity,
    canonical_frontier:u64,
    profile:FrozenResearchProfile,
    levels:[u8;5],
    // Exactly fifteen slots maximum; no unbounded deserialized purchase list.
    paid:[Option<PaidRank>;MAX_PURCHASES],
    paid_len:u8,
    order_frontier:[Option<u32>;2],
}
pub struct GlobalResearch {
    world:WorldIdentity,
    forest:ForestWorldIdentity,
    profile:FrozenResearchProfile,
    levels:[u8;5],
    paid:[Option<PaidRank>;MAX_PURCHASES],
    paid_len:usize,
    order_frontier:[Option<u32>;2],
    faulted:bool,
}
impl GlobalResearch {
    pub fn new(profile:FrozenResearchProfile,owner:&impl ResearchAuthority)->Result<Self,String> {
        if owner.confirmed_rank_order_count()!=0 {
            return Err("fresh research requires empty canonical rank ledger".into());
        }
        Self::new_detached(profile,owner)
    }
    fn new_detached(profile:FrozenResearchProfile,owner:&impl ResearchAuthority)->Result<Self,String> {
        profile.validate()?;
        let world=owner.world_identity();
        let forest=owner.forest_identity().clone();
        forest.validate()?;
        if !owner.mode().normal() || world.epoch==0 || world.profile==0 {
            return Err("research requires real normal host/solo authority".into());
        }
        Ok(Self {
            world,forest,profile,levels:[0;5],paid:[None;MAX_PURCHASES],paid_len:0,
            order_frontier:[None;2],faulted:false,
        })
    }
    fn check(&self,owner:&impl ResearchAuthority)->Result<(),String> {
        if self.faulted || !owner.mode().normal() || self.world!=owner.world_identity()
            || &self.forest!=owner.forest_identity()
        {
            return Err("foreign or faulted research authority".into());
        }
        Ok(())
    }
    pub fn rank(&self,t:ResearchTrack)->u8 { self.levels[t.index()] }
    pub fn levels(&self)->[u8;5] { self.levels }
    pub fn frozen_identity_bytes(&self)->Result<Vec<u8>,String> {self.profile.frozen_identity_bytes()}
    pub fn faulted(&self)->bool { self.faulted }
    pub(crate) fn checkpoint_order_frontier(&self)->[Option<u32>;2] {self.order_frontier}
    pub fn effects(&self)->ResearchEffects {
        let r=|t| self.profile.curve(t).factor(self.rank(t));
        ResearchEffects {
            normal_heat:r(ResearchTrack::Thermodynamics), scanner_range:r(ResearchTrack::Geology),
            machine_storage_capacity:r(ResearchTrack::Engineering),
            machine_drive_efficiency:r(ResearchTrack::Engineering),
            autonomous_route_efficiency:r(ResearchTrack::Robotics),
            plasma_process:r(ResearchTrack::Plasma),
        }
    }
    pub fn paid_orders(&self)->impl Iterator<Item=PaidRank> + '_ {
        self.paid[..self.paid_len].iter().flatten().copied()
    }
    fn missing(&self,node:ResearchNode)->Vec<ResearchNode> {
        prerequisites(node).unwrap_or_default().into_iter()
            .filter(|n| self.rank(n.track)<n.level).collect()
    }
    pub fn quote(&self,owner:&impl ResearchAuthority,node:ResearchNode)->Result<ResearchQuote,String> {
        self.check(owner)?;
        let rank=self.rank(node.track);
        let curve=self.profile.curve(node.track);
        let mut quote=ResearchQuote {
            node,status:QuoteStatus::InvalidTarget,price:None,current_factor:curve.factor(rank),
            target_factor:None,missing:Vec::new(),
        };
        if !node.valid() { return Ok(quote); }
        quote.price=curve.price(node.level-1);
        quote.target_factor=Some(curve.factor(node.level));
        quote.missing=self.missing(node);
        let balance=owner.available_team_balance();
        quote.status=if node.level<=rank { QuoteStatus::AlreadyOwned }
            else if node.level!=rank+1 { QuoteStatus::OutOfSequence }
            else if !quote.missing.is_empty() { QuoteStatus::MissingPrerequisite }
            else if !balance.is_finite() || balance<0.0 || quote.price.is_none_or(|p| p>balance) {
                QuoteStatus::InsufficientFunds
            } else { QuoteStatus::Ready };
        Ok(quote)
    }

    /// Exact requested level, not "buy next": two concurrent rank-1 clicks
    /// never buy rank 2. Authenticate before consuming even failed requests.
    pub fn purchase(
        &mut self,owner:&mut impl ResearchAuthority,order:OrderId,node:ResearchNode,
    )->Result<ResearchReceipt,String> {
        self.check(owner)?;
        if let Err(error)=self.validate_paid(owner) {
            self.faulted=true;
            return Err(error);
        }
        let player=usize::from(order.player);
        if player>=self.order_frontier.len() || order.seq==0 || !owner.authorize_rank_order(order,node) {
            return Err("unauthorized research order".into());
        }
        let rank=self.rank(node.track);
        if let Some(old)=self.paid_orders().find(|p| p.order==order) {
            if old.node!=node {return Err("research order reused for another rank".into());}
            return Ok(ResearchReceipt {status:PurchaseStatus::AlreadyConfirmed,node,charged:0.0,rank});
        }
        if self.order_frontier[player].is_some_and(|seq| order.seq<=seq) {
            return Ok(ResearchReceipt {status:PurchaseStatus::StaleOrder,node,charged:0.0,rank});
        }
        let quote=self.quote(owner,node)?;
        self.order_frontier[player]=Some(order.seq);
        if quote.status!=QuoteStatus::Ready {
            return Ok(ResearchReceipt {status:PurchaseStatus::Denied(quote.status),node,charged:0.0,rank});
        }
        if self.paid_len>=MAX_PURCHASES { return Err("research record capacity exhausted".into()); }
        let proposed=PaidRank {order,node,euros:quote.price.ok_or("invalid research price")?};
        let receipt=match owner.debit_rank_once(RankDebitQuote(self.world,self.frozen_identity_bytes()?,proposed)) {
            Ok(DebitResult::Rejected)=> {
                if owner.confirmed_rank_order(proposed) {
                    self.faulted=true;
                    return Err("inconsistent rejected research debit".into());
                }
                return Ok(ResearchReceipt {status:PurchaseStatus::LedgerRejected,node,charged:0.0,rank});
            }
            Ok(DebitResult::Committed(actual))=>actual,
            Err(error)=> {self.faulted=true;return Err(error);}
        };
        if !receipt.same(proposed) || !owner.confirmed_rank_order(receipt)
            || owner.confirmed_rank_order_count()!=self.paid_len+1
        {
            self.faulted=true;
            return Err("unconfirmed or mismatching research debit receipt".into());
        }
        // No fallible state change after the confirmed receipt. Only this
        // new rank becomes active, and no price or area is booked again.
        self.paid[self.paid_len]=Some(receipt);
        self.paid_len+=1;
        self.levels[node.track.index()]=node.level;
        Ok(ResearchReceipt {status:PurchaseStatus::Purchased,node,charged:receipt.euros,rank:node.level})
    }
    fn validate_paid(&self,owner:&impl ResearchAuthority)->Result<(),String> {
        let mut seen=BTreeSet::new();
        if self.paid_len!=owner.confirmed_rank_order_count()
            || self.paid_orders().any(|r| !seen.insert(r.order) || !owner.confirmed_rank_order(r))
        {
            return Err("research paid rank set does not equal canonical ledger".into());
        }
        Ok(())
    }

    /// Bounded optional payload only, using the same actual shared outer
    /// checkpoint and canonical paid ledger. No separate save file.
    pub fn capture_chunk(&self,owner:&impl ResearchAuthority)->Result<Vec<u8>,String> {
        self.check(owner)?;
        self.validate_paid(owner)?;
        let snap=ResearchSnapshot {
            schema:RESEARCH_SCHEMA,tree_version:TREE_VERSION,world:self.world,forest:self.forest.clone(),
            canonical_frontier:owner.confirmed_frontier(),profile:self.profile.clone(),levels:self.levels,
            paid:self.paid,paid_len:self.paid_len as u8,order_frontier:self.order_frontier,
        };
        let bytes=postcard::to_stdvec(&snap).map_err(|e|e.to_string())?;
        if bytes.len()>MAX_RESEARCH_BYTES {return Err("research chunk too large".into());}
        Ok(bytes)
    }
    /// Full old/new restore and paid-prefix comparison are performed by
    /// the outer owner. Also preserve the domain's rejected-order frontier.
    pub(crate) fn validate_checkpoint_successor(old:&[u8],new:&[u8])->Result<(),String> {
        fn decode(bytes:&[u8])->Result<ResearchSnapshot,String> {
            if bytes.is_empty()||bytes.len()>MAX_RESEARCH_BYTES {return Err("invalid research successor size".into());}
            let (s,rest)=postcard::take_from_bytes::<ResearchSnapshot>(bytes).map_err(|e|e.to_string())?;
            if !rest.is_empty()||s.schema!=RESEARCH_SCHEMA {return Err("invalid research successor schema".into());}
            Ok(s)
        }
        let a=decode(old)?; let b=decode(new)?;
        if a.world!=b.world||a.forest!=b.forest||a.canonical_frontier>b.canonical_frontier
            ||a.order_frontier.iter().zip(b.order_frontier).any(|(x,y)|*x>y)
        {return Err("research checkpoint loses confirmed or denied request frontier".into());}
        Ok(())
    }
    pub fn restore_chunk(
        bytes:&[u8],profile:&FrozenResearchProfile,owner:&impl ResearchAuthority,
    )->Result<Self,String> {
        if bytes.is_empty() || bytes.len()>MAX_RESEARCH_BYTES {return Err("invalid research chunk size".into());}
        let (snap,rest)=postcard::take_from_bytes::<ResearchSnapshot>(bytes).map_err(|e|e.to_string())?;
        let mut state=Self::new_detached(profile.clone(),owner)?;
        let count=usize::from(snap.paid_len);
        if !rest.is_empty() || snap.schema!=RESEARCH_SCHEMA || snap.tree_version!=TREE_VERSION
            || snap.world!=state.world || snap.forest!=state.forest || snap.profile!=*profile
            || postcard::to_stdvec(&snap.forest).map_err(|e|e.to_string())?
                != postcard::to_stdvec(&state.forest).map_err(|e|e.to_string())?
            || snap.canonical_frontier!=owner.confirmed_frontier() || count>MAX_PURCHASES
            || snap.paid[..count].iter().any(Option::is_none)
            || snap.paid[count..].iter().any(Option::is_some)
            || snap.order_frontier.iter().any(|v| *v==Some(0))
        {
            return Err("foreign, stale or invalid research snapshot".into());
        }
        let mut last:[Option<u32>;2]=[None;2];
        for r in snap.paid[..count].iter().flatten().copied() {
            let i=usize::from(r.order.player);
            if i>=last.len() || r.order.seq==0 || last[i].is_some_and(|seq|r.order.seq<=seq)
                || snap.order_frontier[i].is_none_or(|seq|r.order.seq>seq)
                || !r.node.valid() || state.rank(r.node.track)+1!=r.node.level
                || !state.missing(r.node).is_empty()
                || state.profile.curve(r.node.track).price(r.node.level-1)
                    .is_none_or(|price|price.to_bits()!=r.euros.to_bits())
            {
                return Err("invalid restored research order/rank chain".into());
            }
            last[i]=Some(r.order.seq);
            state.levels[r.node.track.index()]=r.node.level;
            state.paid[state.paid_len]=Some(r);
            state.paid_len+=1;
        }
        if state.levels!=snap.levels {return Err("research rank without exact purchase".into());}
        state.order_frontier=snap.order_frontier;
        state.validate_paid(owner)?;
        Ok(state)
    }
}
