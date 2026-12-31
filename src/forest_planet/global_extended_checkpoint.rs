//! E249 opt-in extended authority checkpoint and single external-spend
//! ledger. Real checked research/industry/garage tokens, one existing wallet,
//! no free-form spending restore or silent V1/V2 migration.
use crate::{
    fleet::{Garage, GarageSpend, GarageSpendKind},
    fleet_profiles::{FleetProfiles,FleetResearchFactors,ValidatedGarageLedger},
    global_checkpoint::{self, AuthorityExpectation, CheckpointContext, CheckpointExpectation,
        GlobalCheckpoint, LoadedGlobalCheckpoint, MAX_FILE_BYTES},
    global_coop_adapter::{ExternalWalletDebit, ExtendedProfileIdentity},
    global_industry_state::{IndustryAuthority, IndustryDebitQuote, IndustryItem, IndustrySettings,
        IndustryState, MAX_INDUSTRY_BYTES, PaidIndustryOrder,GAS_GENERATOR_MODEL_PATH,GAS_GENERATOR_MODEL_BYTES,GAS_GENERATOR_MODEL_GIT_BLOB},
    global_object_frost::GlobalObjectMarks,
    global_progress_stats::{self, GlobalProgressStats, MAX_STATS_BYTES, ProgressAuthority},
    global_research::{self, AuthorityMode, DebitResult, FrozenResearchProfile, GlobalResearch,
        MAX_RESEARCH_BYTES, PaidRank, RankDebitQuote, ResearchAuthority, ResearchNode, ResearchTrack},
    global_save_adapter::{self, LoadedGlobal},
    global_story_adapter::GlobalStoryAdapter,
    global_supply::{self,bounded_rows,StoragePowerSnapshot,BuildLinks,gas_generator::FrozenGasGeneratorTerms},
    global_world_time::WorldTimeSnapshot,
    global_vegetation_icicles::owner_tree_bank::{VerifiedOwnerTreeBank,VerifiedPinnedAsset},
    preview_world_support::NormalHomebasePlan,
    preview_economy::{ForestEconomy,ResearchHeatFactors},
    replica::{ReplicaSnapshot, WorldIdentity},
    save::{ForestSave, ForestWorldIdentity},
    thaw::{FINE_FACE_RESOLUTION, SMALL_FACE_RESOLUTION, LARGE_FACE_RESOLUTION, FrostSurface},
};
use serde::{Deserialize, Deserializer, Serialize};
use std::{collections::{BTreeMap,BTreeSet},path::Path,sync::Arc};
#[path="../planet/daylight_core.rs"]
mod industry_daylight;
#[path="global_station.rs"]
pub(crate) mod station;
#[path="robot_contact_plane.rs"]
pub(crate) mod robot_contact_plane;
use robot_contact_plane::{FrozenRobotTrackProfile,VerifiedRobotTrackSource};
use station::{FrozenStationSelection,StationAdmittedTerms,StationPurchaseReceipt,StationStage};
#[path="global_compact_extended_checkpoint.rs"]
mod compact_extended;
pub(crate) use compact_extended::{CompactExtendedCheckpointRead,CompactExtendedLoaded,
    COMPACT_EXTENDED_CHECKPOINT_EXTENSION,MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES,COMPACT_EXTENDED_FROST_LIMITS,
    validated_compact_extended_identity,capture_compact_extended_checkpoint,
    load_compact_extended_checkpoint,load_selected_compact_extended_checkpoint,load_compact_extended_checkpoint_successor,
    write_compact_extended_checkpoint,write_compact_extended_checkpoint_new,
    COMPACT_EXTENDED_HOST_CHECKPOINT_EXTENSION,COMPACT_EXTENDED_HOST_V15_CHECKPOINT_EXTENSION,COMPACT_EXTENDED_HOST_HD_V16_CHECKPOINT_EXTENSION,COMPACT_EXTENDED_HOST_HD_COMBINED_V17_CHECKPOINT_EXTENSION,COMPACT_EXTENDED_HOST_HD_COMBINED_GENERATOR_V19_CHECKPOINT_EXTENSION,COMPACT_EXTENDED_HOST_HD_COMBINED_LOCAL_SPLIT_CHECKPOINT_EXTENSION,validated_compact_extended_network_identity,
    capture_compact_extended_host_checkpoint,load_selected_compact_extended_host_checkpoint,
    load_compact_extended_host_checkpoint_successor,
    write_compact_extended_host_checkpoint,write_compact_extended_host_checkpoint_new,
    PagedExtendedMode,validated_paged_compact_extended_identity,capture_paged_compact_extended_checkpoint,
    capture_paged_compact_extended_host_checkpoint,load_selected_paged_compact_extended_checkpoint,
    load_paged_compact_extended_checkpoint_successor,write_paged_compact_extended_checkpoint,
    PAGED_EXTENDED_SOLO_EXTENSION,PAGED_EXTENDED_HOST_EXTENSION,PAGED_EXTENDED_LOCAL_SPLIT_EXTENSION};


use crate::global_movement::jetpack::{FrozenJetpackProfile,ConfirmedJetpackReserve,JetpackReserveRecord};
const LEDGER_SCHEMA:u16=2; // explicit persistent local external admissions; no old V3 import
const MAX_ORDERS:usize=512+64+15+5+2;
const MAX_JETPACK_ORDERS:usize=MAX_ORDERS+1; // at most Workshop + Hangar, no recurring stage rows
const MAX_LEDGER_BYTES:usize=512*1024;
const MAX_GARAGE_BYTES:usize=4096;
const MAX_TIME_BYTES:usize=1024;
pub const EXTENDED_SCHEMA:u16=3;
pub const STORAGE_EXTENDED_SCHEMA:u16=4;
pub const STATION_EXTENDED_SCHEMA:u16=5;
/// Explicit selected normal station + industry + electrical Fleet storage.
pub const COMBINED_STATION_EXTENDED_SCHEMA:u16=6;
/// Explicit selected local Solo original Jetpack. This new frame has fixed
/// optional storage/station slots plus mandatory selected-pack state.
pub const JETPACK_EXTENDED_SCHEMA:u16=7;
const MAX_JETPACK_BYTES:usize=256;
const MAX_STATION_BYTES:usize=256;
const MAX_STORAGE_POWER_BYTES:usize=128*1024;
const FRAME_HEADER:usize=26;
const SECTION_COUNT:usize=7;
const SECTION_HEADER:usize=SECTION_COUNT*8;
const MAX_EXTENDED_BYTES:usize=FRAME_HEADER+SECTION_HEADER+24+MAX_STORAGE_POWER_BYTES+MAX_STATION_BYTES+MAX_JETPACK_BYTES+MAX_FILE_BYTES
    +MAX_LEDGER_BYTES+MAX_INDUSTRY_BYTES+MAX_RESEARCH_BYTES+MAX_GARAGE_BYTES
    +MAX_STATS_BYTES+MAX_TIME_BYTES;

#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd,Serialize,Deserialize)]
pub struct SharedOrderId {pub player:u8,pub seq:u32}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Serialize,Deserialize)]
enum ExternalItem {
    Industry(IndustryItem),
    Research(ResearchNode),
    Vehicle(u8),
    // Append only: existing V3/V4 postcard enum ordinals are unchanged.
    Station{target:StationStage,source:u64,frame:u64},
    // New append-only schema-7 typed purchase. Existing postcard ordinals
    // and old ledger field bytes are exactly unchanged.
    Jetpack{prerequisite:u8,source:u64,frame:u64},
}
#[derive(Clone,Copy,Debug,Serialize,Deserialize)]
struct PaidOrder {order:SharedOrderId,item:ExternalItem,euros:f64}
impl PaidOrder {
    fn same(self,other:Self)->bool {
        self.order==other.order&&self.item==other.item&&self.euros.to_bits()==other.euros.to_bits()
    }
    fn industry(order:PaidIndustryOrder)->Self {
        Self {order:SharedOrderId {player:order.order.player,seq:order.order.seq},
            item:ExternalItem::Industry(order.item),euros:order.euros}
    }
    fn research(order:PaidRank)->Self {
        Self {order:SharedOrderId {player:order.order.player,seq:order.order.seq},
            item:ExternalItem::Research(order.node),euros:order.euros}
    }
    fn item_key(self)->ItemKey {
        match self.item {
            ExternalItem::Industry(IndustryItem::Building{id,..})=>ItemKey::Building(id.0),
            ExternalItem::Industry(IndustryItem::Robot{id,..})=>ItemKey::Robot(id.0),
            ExternalItem::Research(n)=>ItemKey::Research(n),
            ExternalItem::Vehicle(i)=>ItemKey::Vehicle(i),
            ExternalItem::Station{target,..}=>ItemKey::Station(target),
            ExternalItem::Jetpack{..}=>ItemKey::Jetpack,
        }
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd)]
enum ItemKey {Building(u32),Robot(u32),Research(ResearchNode),Vehicle(u8),Station(StationStage),Jetpack}
#[derive(Clone,Copy,Debug,Default,PartialEq,Serialize,Deserialize)]
struct ChargeFrontier {
    last_confirmed_frame:Option<u64>,
    delivered_kwh:f64,
    euros:f64,
    count:u64,
}
impl ChargeFrontier {
    fn valid(self)->bool {
        self.delivered_kwh.is_finite()&&self.delivered_kwh>=0.0
            && self.euros.is_finite()&&self.euros>=0.0
            && (self.delivered_kwh==0.0)==(self.euros==0.0)
            && (self.last_confirmed_frame.is_some())==(self.euros>0.0)
            && self.last_confirmed_frame!=Some(0)
            && (self.count>0)==self.last_confirmed_frame.is_some()
            && self.last_confirmed_frame.is_none_or(|frame|self.count<=frame)
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct PendingAdmission {order:SharedOrderId,item:ExternalItem}
/// One trusted local Solo/Host request, never supplied by a guest or wire.
/// Dropping an unsettled token does not allow saving: the authoritative
/// ledger retains the pending admission until its exact debit/denial closes.
pub(crate) struct LocalExternalAdmission {owner:Arc<()>,world:WorldIdentity,pending:PendingAdmission}
impl LocalExternalAdmission {pub(crate) fn order(&self)->SharedOrderId {self.pending.order}}
/// Sole actual paid Jetpack order receipt. The later selected owner consumes
/// this once to install the *initial* reserve, not to refill a restored pack.
/// No Clone/Copy/serde or public constructor.
pub(crate) struct JetpackPurchaseReceipt{world:WorldIdentity,order:SharedOrderId,source:u64,frame:u64,initial:JetpackReserveRecord}
impl JetpackPurchaseReceipt{
    pub(crate) fn consume(self)->(WorldIdentity,SharedOrderId,u64,u64,JetpackReserveRecord){(self.world,self.order,self.source,self.frame,self.initial)}
}
/// Exact existing original purchase prerequisite (some genuinely owned
/// non-Atem tool), using the selected actual Forest catalogue. No scanner,
/// sandbox, guessed item, or unrelated external order grants ownership.
pub(crate) fn jetpack_prerequisite(e:&ForestEconomy)->Option<u8>{
    (!e.sandbox()).then(||(1..e.tools().len()).find(|&i|e.is_owned(i)&&e.tools()[i].supported&&e.tools()[i].id!="atem")
        .and_then(|i|u8::try_from(i).ok())).flatten()
}
fn jetpack_prerequisite_valid(e:&ForestEconomy,owned:&[usize],index:u8)->bool{
    let i=usize::from(index);i>0&&owned.contains(&i)&&e.tools().get(i).is_some_and(|t|t.supported&&t.id!="atem")
}
pub(crate) enum GarageDebitKey {
    Purchase(LocalExternalAdmission),
    Charge {confirmed_frame:u64},
}
#[derive(Serialize,Deserialize)]
struct LedgerSnapshot {
    schema:u16,
    world:WorldIdentity,
    forest:ForestWorldIdentity,
    source_frontier:u64,
    admitted:[Option<u32>;2],
    #[serde(deserialize_with="bounded_orders")]
    orders:Vec<PaidOrder>,
    charge:[ChargeFrontier;5],
    // Chronological addition in exactly the same order as Garage::charge.
    garage_charge_total:f64,
}
fn bounded_orders<'de,D:Deserializer<'de>>(d:D)->Result<Vec<PaidOrder>,D::Error> {
    bounded_rows::<D,PaidOrder,MAX_JETPACK_ORDERS>(d)
}
fn rounding(a:f64,b:f64)->f64 {64.0*f64::EPSILON*a.abs().max(b.abs()).max(1.0)}
fn near_money(a:f64,b:f64)->bool {
    a.is_finite()&&b.is_finite()&&(a-b).abs()<=rounding(a,b)
}
/// Standard conservative positive f64 summation bound. Count derives from
/// bounded paid ranks/buildings and actual monotone confirmed charge frames,
/// not a caller's arbitrary epsilon. Chronological overall Garage amount is
/// still checked bit-for-bit against its actual ledger.
fn accumulated_rounding(a:f64,b:f64,count:u64)->f64 {
    let n=(count as f64+64.0)*f64::EPSILON;
    // Outside a well-conditioned sum we cannot prove precision.
    if n>=1e-4 {return 0.0;}
    (4.0*n/(1.0-n))*a.abs().max(b.abs()).max(1.0)
}
fn accumulated_match(a:f64,b:f64,count:u64)->bool {
    a.is_finite()&&b.is_finite()&&(a-b).abs()<=accumulated_rounding(a,b,count)
}
fn validate_representable_debit(e:&ForestEconomy,cost:f64)->Result<(),String> {
    let before=e.persistence_terms().2;
    let after=before+cost;
    if !cost.is_finite()||cost<=0.0||!after.is_finite()||after<=before {
        return Err("external debit cannot advance actual wallet spend".into());
    }
    Ok(())
}
fn debit_actual(e:&mut ExternalWalletDebit<'_>,cost:f64)->Result<(),String> {
    validate_representable_debit(e.economy(),cost)?;
    e.debit_checked(cost)
}
// Restore is an independent detached reconstruction, never a live bridge
// debit or an unrestricted expense on a caller's active economy.
fn restore_detached_debit(e:&mut ForestEconomy,cost:f64)->Result<(),String> {
    validate_representable_debit(e,cost)?;
    e.pay_vehicle(cost)
}
fn tool_indices(e:&ForestEconomy)->Vec<usize> {
    let mut owned:Vec<_>=(0..e.tools().len()).filter(|&i|e.is_owned(i)).collect();
    owned.sort_by(|&a,&b|e.tools()[a].id.cmp(&e.tools()[b].id));
    owned
}

/// Derived, nonpersisted lookup over the one canonical ordered paid Vec.
/// The order-ID map points to the exact original row (including price bits),
/// not a hash or a second spending history. Both indexes, counts and sum are
/// rebuilt by the sole checked insertion path on detached restore as well.
#[derive(Default)]
struct PaidOrderIndex {
    positions:BTreeMap<SharedOrderId,usize>,
    items:BTreeSet<ItemKey>,
    industry_count:usize,
    research_count:usize,
    // Same left-to-right addition of positive paid prices as the Vec sum.
    // Only the overflow preflight uses this; checkpoint money proof still
    // uses the original ordered Vec and chronological Garage sum.
    ordered_total:f64,
}
impl PaidOrderIndex {
    fn contains_exact(&self,orders:&[PaidOrder],record:PaidOrder)->bool {
        self.positions.get(&record.order).and_then(|&position|orders.get(position))
            .is_some_and(|row|row.same(record))
    }
    fn insert_checked(&mut self,position:usize,record:PaidOrder) {
        let old=self.positions.insert(record.order,position);
        let new_item=self.items.insert(record.item_key());
        debug_assert!(old.is_none()&&new_item);
        match record.item {
            ExternalItem::Industry(_)=>self.industry_count+=1,
            ExternalItem::Research(_)=>self.research_count+=1,
            _=>{},
        }
        self.ordered_total+=record.euros;
    }
}

/// Additive paid history only. It never derives wallet balance, pays income
/// or owns a second wallet. The active Session passes its one actual
/// ForestEconomy into the non-replayable debit methods.
pub struct SharedExternalLedger {
    owner:Arc<()>, // nonpersisted live admission identity, fresh after restore
    world:WorldIdentity,
    forest:ForestWorldIdentity,
    orders:Vec<PaidOrder>,
    order_index:PaidOrderIndex,
    frontier:[Option<u32>;2],
    admitted:[Option<u32>;2],
    pending:Option<PendingAdmission>,
    bindings:FrozenBindings,
    charge:[ChargeFrontier;5],
    garage_charge_total:f64,
}
impl SharedExternalLedger {
    pub fn fresh(world:WorldIdentity,forest:&ForestWorldIdentity,economy:&ForestEconomy,profiles:&ExtendedProfiles)->Result<Self,String> {
        let tools=economy.persisted_tool_subtotal(&tool_indices(economy),economy.selected_index())?;
        if economy.sandbox() || economy.configured_heat_enabled()!=profiles.configured_heat
            || !near_money(economy.persistence_terms().2,tools) {
            return Err("fresh external ledger requires actual tool-only normal wallet".into());
        }
        Self::empty(world,forest,profiles)
    }
    fn empty(world:WorldIdentity,forest:&ForestWorldIdentity,profiles:&ExtendedProfiles)->Result<Self,String> {
        forest.validate()?;
        if world.epoch==0||world.profile==0 {return Err("invalid external ledger world".into());}
        Ok(Self {
            owner:Arc::new(()),world,forest:forest.clone(),orders:Vec::new(),order_index:PaidOrderIndex::default(),frontier:[None;2],
            admitted:[None;2],pending:None,bindings:FrozenBindings::new(profiles)?,charge:[ChargeFrontier::default();5],garage_charge_total:0.0,
        })
    }
    /// One shared persisted external order namespace for actual trusted
    /// local requests. No guest admission until its authenticated native
    /// request protocol exists. Failed commands still consume their serial.
    fn admit_local(&mut self,world:WorldIdentity,item:ExternalItem)->Result<LocalExternalAdmission,String> {
        if self.world!=world||self.pending.is_some() {return Err("foreign or unsettled external admission".into());}
        let supported=match item {
            ExternalItem::Industry(_)=>self.bindings.industry.is_some(),
            ExternalItem::Research(_)=>self.bindings.research.is_some(),
            ExternalItem::Vehicle(i)=>i<5&&self.bindings.fleet.is_some(),
            ExternalItem::Station{target,frame,..}=>target!=StationStage::Base&&frame>0&&self.bindings.station.is_some(),
            ExternalItem::Jetpack{prerequisite,frame,..}=>prerequisite>0&&frame>0&&self.bindings.jetpack.is_some(),
        };
        if !supported {return Err("external admission capability unavailable".into());}
        let seq=self.admitted[0].unwrap_or(0).checked_add(1).ok_or("external admission serial exhausted")?;
        let pending=PendingAdmission{order:SharedOrderId{player:0,seq},item};
        self.admitted[0]=Some(seq);
        self.pending=Some(pending);
        Ok(LocalExternalAdmission{owner:self.owner.clone(),world,pending})
    }
    pub(crate) fn admit_industry(&mut self,world:WorldIdentity,item:IndustryItem)->Result<LocalExternalAdmission,String> {
        self.admit_local(world,ExternalItem::Industry(item))
    }
    pub(crate) fn admit_research(&mut self,world:WorldIdentity,node:ResearchNode)->Result<LocalExternalAdmission,String> {
        self.admit_local(world,ExternalItem::Research(node))
    }
    pub(crate) fn admit_vehicle(&mut self,world:WorldIdentity,tier:usize)->Result<LocalExternalAdmission,String> {
        let i=u8::try_from(tier).map_err(|_|"invalid vehicle admission tier")?;
        self.admit_local(world,ExternalItem::Vehicle(i))
    }
    pub(crate) fn admit_jetpack(&mut self,world:WorldIdentity,prerequisite:u8,source:u64,frame:u64)->Result<LocalExternalAdmission,String>{
        self.admit_local(world,ExternalItem::Jetpack{prerequisite,source,frame})
    }
    pub(crate) fn jetpack_owned(&self)->bool{self.order_index.items.contains(&ItemKey::Jetpack)}
    /// The same live owner Arc used by every admitted external order. It
    /// is not serialized and changes on detached restore, including the
    /// case where a restored FrostSurface occupies the previous address.
    pub(crate) fn authority_lifetime(&self)->&Arc<()> {&self.owner}
    pub(crate) fn admit_station(&mut self,terms:&StationAdmittedTerms)->Result<LocalExternalAdmission,String>{
        if !terms.matches_lifetime(&self.owner){return Err("foreign station order lifetime".into());}
        self.admit_local(terms.world(),ExternalItem::Station{target:terms.target(),source:terms.source(),frame:terms.frame()})
    }
    fn matches_admission(&self,token:&LocalExternalAdmission,world:WorldIdentity,record:PendingAdmission)->bool {
        Arc::ptr_eq(&self.owner,&token.owner)&&self.world==world&&token.world==world
            &&token.pending==record&&self.pending==Some(record)
    }
    pub(crate) fn permits_rank(&self,token:&LocalExternalAdmission,world:WorldIdentity,order:global_research::OrderId,node:ResearchNode)->bool {
        self.matches_admission(token,world,PendingAdmission{order:SharedOrderId{player:order.player,seq:order.seq},item:ExternalItem::Research(node)})
    }
    fn resolve_admission(&mut self,token:LocalExternalAdmission,world:WorldIdentity,record:PendingAdmission)->Result<(),String> {
        if !self.matches_admission(&token,world,record) {return Err("paid checkout does not match the live admitted request".into());}
        self.pending=None;
        Ok(())
    }
    pub(crate) fn cancel_local(&mut self,token:LocalExternalAdmission)->Result<(),String> {
        let record=token.pending;
        self.resolve_admission(token,self.world,record)
    }
    fn check_domain_frontier(&self,frontier:[Option<u32>;2])->Result<(),String> {
        if frontier.iter().zip(self.admitted).any(|(a,b)|*a==Some(0)||*a>b) {
            return Err("domain contains a request beyond the canonical admitted frontier".into());
        }
        Ok(())
    }
    fn check(&self,world:WorldIdentity,e:&ExternalWalletDebit<'_>)->Result<(),String> {
        if self.world!=world||e.world_identity()!=world||e.economy().sandbox()
            ||e.economy().configured_heat_enabled()!=self.bindings.configured_heat||!e.economy().balance().is_finite() {
            return Err("foreign or sandbox external debit authority".into());
        }
        Ok(())
    }
    fn check_record(&self,record:PaidOrder)->Result<(),String> {
        let i=usize::from(record.order.player);
        if i!=0||record.order.seq==0||self.admitted[i].is_none_or(|s|record.order.seq>s)
            ||self.frontier[i].is_some_and(|s|record.order.seq<=s)|| self.orders.len()>=MAX_ORDERS+usize::from(self.bindings.jetpack.is_some())||!record.euros.is_finite()
            ||matches!(record.item,ExternalItem::Jetpack{..})&&self.bindings.jetpack.is_none()||record.euros<=0.0
            || self.order_index.positions.contains_key(&record.order)||self.order_index.items.contains(&record.item_key())
            || !(self.order_index.ordered_total+record.euros).is_finite()
        {
            return Err("duplicate, stale or invalid external paid order".into());
        }
        Ok(())
    }
    fn insert_record(&mut self,record:PaidOrder) {
        self.frontier[usize::from(record.order.player)]=Some(record.order.seq);
        self.order_index.insert_checked(self.orders.len(),record);
        self.orders.push(record);
    }
    fn commit(&mut self,world:WorldIdentity,e:&mut ExternalWalletDebit<'_>,record:PaidOrder)->Result<(),String> {
        self.check(world,e)?;
        self.check_record(record)?;
        // Exactly the existing wallet spend operation. All fallible local
        // checks are complete; the bookkeeping insert after debit cannot fail.
        debit_actual(e,record.euros)?;
        self.insert_record(record);
        Ok(())
    }
    pub(crate) fn debit_industry(
        &mut self,e:&mut ExternalWalletDebit<'_>,quote:IndustryDebitQuote,admission:LocalExternalAdmission,
    )->Result<(),String> {
        let (world,frozen,order)=quote.consume();
        let record=PaidOrder::industry(order);
        self.resolve_admission(admission,world,PendingAdmission{order:record.order,item:record.item})?;
        if self.bindings.industry.as_ref()!=Some(&frozen) {
            return Err("industry checkout from wrong frozen profile".into());
        }
        self.commit(world,e,record)
    }
    pub(crate) fn debit_research(
        &mut self,e:&mut ExternalWalletDebit<'_>,quote:RankDebitQuote,admission:LocalExternalAdmission,
    )->Result<DebitResult,String> {
        let (world,frozen,order)=quote.consume();
        let record=PaidOrder::research(order);
        self.resolve_admission(admission,world,PendingAdmission{order:record.order,item:record.item})?;
        if self.bindings.research.as_ref()!=Some(&frozen) {
            return Err("research checkout from wrong frozen profile".into());
        }
        self.check(world,e)?;
        self.check_record(record)?;
        // pay_vehicle is fail-before-mutation. A declined debit is explicit
        // and never creates a paid row, unlike an uncertain remote payment.
        if debit_actual(e,record.euros).is_err(){return Ok(DebitResult::Rejected);}
        self.insert_record(record);
        Ok(DebitResult::Committed(order))
    }
    /// A station advances this actual same wallet only once. The native
    /// caller has already consumed its current physical intent and holds
    /// the distinct prepared publication capability. No free-form price or
    /// post-debit stage insertion callback is accepted here.
    pub(crate) fn debit_station(&mut self,e:&mut ExternalWalletDebit<'_>,terms:StationAdmittedTerms,
        admission:LocalExternalAdmission,selection:&FrozenStationSelection,research:&GlobalResearch,
        source:u64,frame:u64)->Result<StationPurchaseReceipt,String>{
        let world=terms.world();let target=terms.target();let order=admission.order();
        let record=PaidOrder{order,item:ExternalItem::Station{target,source:terms.source(),frame:terms.frame()},euros:terms.euros()};
        self.resolve_admission(admission,world,PendingAdmission{order,item:record.item})?;
        if !terms.matches_lifetime(&self.owner)||terms.source()!=source||terms.frame()!=frame||frame==0
            ||!selection.matches_research(research)?||selection.price(target).map(f64::to_bits)!=Some(record.euros.to_bits()){
            return Err("foreign or stale actual station debit terms".into());
        }
        let prior=self.validated_station(Some(selection),Some(research),source,Some(frame))?
            .ok_or("actual station capability unavailable")?;
        if target.predecessor()!=Some(prior.stage)||research.rank(ResearchTrack::Engineering)<1
            ||prior.last_paid_frame.is_some_and(|last|last>=frame){return Err("station purchase prerequisite/frontier mismatch".into());}
        self.commit(world,e,record)?;
        Ok(StationPurchaseReceipt::from_paid(world,order,target,source,frame,record.euros))
    }
    /// One actual shared-wallet checkout, same admitted order namespace and
    /// exact captured local predecessor/source/frame. The selected owner
    /// checks actual Solo role and current scene before admitting the token.
    /// A rejected checkout settles the admission without creating a row.
    pub(crate) fn debit_jetpack(&mut self,e:&mut ExternalWalletDebit<'_>,admission:LocalExternalAdmission,
        profile:&FrozenJetpackProfile,source:u64,frame:u64)->Result<JetpackPurchaseReceipt,String>{
        let world=e.world_identity();let order=admission.order();
        let item=admission.pending.item;
        let ExternalItem::Jetpack{prerequisite,source:quoted_source,frame:quoted_frame}=item else{return Err("not an actual admitted jetpack order".into());};
        self.resolve_admission(admission,world,PendingAdmission{order,item})?;
        if self.bindings.jetpack.as_deref()!=Some(profile.frozen_bytes().as_slice())||source!=quoted_source||frame!=quoted_frame||frame==0
            ||!jetpack_prerequisite_valid(e.economy(),&tool_indices(e.economy()),prerequisite)||self.jetpack_owned(){
            return Err("foreign/stale or unavailable actual Jetpack checkout".into());
        }
        // Preflight the full initial reserve before the one actual debit.
        let initial=JetpackReserveRecord{reserve_bits:profile.reserve_capacity_s().to_bits(),ignition_sequence:0};
        ConfirmedJetpackReserve::from_confirmed_record(profile,initial).map_err(str::to_string)?;
        self.commit(world,e,PaidOrder{order,item,euros:profile.price()})?;
        Ok(JetpackPurchaseReceipt{world,order,source,frame,initial})
    }
    pub fn confirmed_industry_order(&self,order:PaidIndustryOrder)->bool {
        self.order_index.contains_exact(&self.orders,PaidOrder::industry(order))
    }
    pub fn confirmed_industry_order_count(&self)->usize {
        self.order_index.industry_count
    }
    pub fn confirmed_rank_order(&self,order:PaidRank)->bool {
        self.order_index.contains_exact(&self.orders,PaidOrder::research(order))
    }
    pub fn confirmed_rank_order_count(&self)->usize {
        self.order_index.research_count
    }

    /// The actual fleet checkout invokes this from Garage::buy_via/charge_via
    /// after a real station/owner check. Consume its non-wire checked token
    /// and verify the authoritative pre-debit Garage against all prior paid
    /// receipts. On success Fleet updates Garage exactly once as already
    /// defined; no second payment or synthetic fleet purchase is needed.
    pub(crate) fn debit_garage(
        &mut self,world:WorldIdentity,e:&mut ExternalWalletDebit<'_>,profiles:&FleetProfiles,
        before:&Garage,offer:GarageSpend,key:GarageDebitKey,research:FleetResearchFactors,
        storage:Option<&StoragePowerSnapshot>,
    )->Result<(),String> {
        // A valid typed purchase command settles its admission even when
        // subsequent affordability/profile checks decline before payment.
        let (purchase,charge_frame)=match (offer.kind(),key) {
            (GarageSpendKind::Purchase,GarageDebitKey::Purchase(token))=>{
                let order=token.order();
                let tier=u8::try_from(offer.tier()).map_err(|_|"invalid vehicle tier")?;
                self.resolve_admission(token,world,PendingAdmission{order,item:ExternalItem::Vehicle(tier)})?;
                (Some(order),None)
            }
            (GarageSpendKind::Charge{..},GarageDebitKey::Charge{confirmed_frame})=>(None,Some(confirmed_frame)),
            _=>return Err("vehicle checkout key does not match the real offer".into()),
        };
        self.check(world,e)?;
        if !matches!(profiles.face_resolution,SMALL_FACE_RESOLUTION|FINE_FACE_RESOLUTION|LARGE_FACE_RESOLUTION)
            || self.bindings.fleet.as_ref()!=Some(&postcard::to_stdvec(profiles).map_err(|e|e.to_string())?)
        {
            return Err("extended garage requires the exact frozen fine fleet profile".into());
        }
        if profiles.energy_free_players() && charge_frame.is_some() {
            return Err("energy-free player vehicles cannot accept a paid charge".into());
        }
        offer.validate_researched(profiles,before,e.economy().balance(),research)?;
        let proof=profiles.validate_researched_garage_ledger(
            profiles.version,profiles.face_resolution,before.owned,before.battery,before.paid,before.charge_cost,research,
        )?;
        self.reconcile_garage(Some((&proof,profiles)),research,storage)?;
        let i=offer.tier();
        let cost=offer.cost();
        match (offer.kind(),purchase,charge_frame) {
            (GarageSpendKind::Purchase,Some(order),None)=>{
                self.commit(world,e,PaidOrder {order,item:ExternalItem::Vehicle(i as u8),euros:cost})
            }
            (GarageSpendKind::Charge{delivered_kwh,..},None,Some(confirmed_frame))=>{
                let old=self.charge[i];
                if confirmed_frame==0||self.charge.iter().any(|c|c.last_confirmed_frame.is_some_and(|f|confirmed_frame<=f))
                    ||storage.is_some_and(|s|s.vehicles().iter().any(|r|r.last_frame>=confirmed_frame)){
                    return Err("duplicate or stale vehicle charge frame".into());
                }
                let next=ChargeFrontier {
                    last_confirmed_frame:Some(confirmed_frame),
                    delivered_kwh:old.delivered_kwh+delivered_kwh,euros:old.euros+cost,
                    count:old.count.checked_add(1).ok_or("garage charge counter exhausted")?,
                };
                let total=self.garage_charge_total+cost;
                if !next.valid()||!total.is_finite()||next.euros<=old.euros
                    || next.delivered_kwh<=old.delivered_kwh||total<=self.garage_charge_total
                {
                    return Err("vehicle charge no longer representable".into());
                }
                debit_actual(e,cost)?;
                self.charge[i]=next;
                self.garage_charge_total=total;
                Ok(())
            }
            _=>Err("vehicle checkout key does not match the real offer".into()),
        }
    }

    fn charge_count(&self)->Result<u64,String> {
        validate_charge_frames(&self.charge)
    }

    pub(crate) fn storage_power_enabled(&self)->bool{self.bindings.storage_power}
    /// Immutable terms were validated once when creating/restoring the one
    /// ledger. Repeated live binding checks need no fresh encoding/allocation.
    pub(crate) fn matches_hd_combined_source_terms(&self,terms:(&[u8],&[u8],&[u8]))->bool{
        self.bindings.network_industry_topology_v15&&self.bindings.storage_power&&self.bindings.normal_scene.is_none()
            &&self.bindings.network_hd_scene.as_deref()==Some(terms.0)&&self.bindings.station.as_deref()==Some(terms.1)
            &&self.bindings.jetpack.as_deref()==Some(terms.2)
    }
    pub(crate) fn paid_charge_at(&self,frame:u64)->bool{self.charge.iter().any(|r|r.last_confirmed_frame.is_some_and(|f|f>=frame))}
    fn reconcile_garage(&self,garage:Option<(&ValidatedGarageLedger,&FleetProfiles)>,research:FleetResearchFactors,
        storage:Option<&StoragePowerSnapshot>)->Result<(),String>{
        if self.bindings.storage_power!=storage.is_some(){return Err("storage energy capability/evidence mismatch".into());}
        if garage.is_some_and(|(_,profiles)|profiles.energy_free_players()) {
            if self.garage_charge_total != 0.0 || self.charge.iter().any(|r|r.count!=0||r.last_confirmed_frame.is_some()||r.delivered_kwh!=0.0||r.euros!=0.0)
                || storage.is_some_and(|s|s.vehicles().iter().any(|r|r.count!=0||r.last_frame!=0||r.withdrawn!=0.0||r.installed!=0.0)) {
                return Err("energy-free player fleet has a foreign charge frontier".into());
            }
        }
        if let Some(power)=storage{
            let mut rows:Vec<_>=self.charge.iter().filter_map(|r|r.last_confirmed_frame.map(|f|(f,r.count))).collect();
            rows.extend(power.vehicles().iter().filter(|r|r.count>0).map(|r|(r.last_frame,r.count)));
            rows.sort_unstable();let mut count=0u64;let mut previous=0;
            for (end,n) in rows{
                count=count.checked_add(n).ok_or("combined fleet energy count overflow")?;
                if previous==end||count>end{return Err("impossible combined paid/source charge chronology".into());}
                previous=end;
            }
        }
        let mut owned=[false;5];
        let mut paid=0.0;
        for r in &self.orders {
            if let ExternalItem::Vehicle(i)=r.item {
                let i=usize::from(i);
                let Some((_,profiles))=garage else {return Err("vehicle spend missing garage section".into());};
                let tier=profiles.tiers.get(i).ok_or("invalid paid vehicle id")?;
                if owned[i]||(i>0&&!owned[i-1])||tier.price.to_bits()!=r.euros.to_bits() {
                    return Err("invalid paid vehicle predecessor/price".into());
                }
                owned[i]=true;
                paid+=r.euros;
            }
        }
        if !self.garage_charge_total.is_finite()||self.garage_charge_total<0.0
            || !accumulated_match(self.charge.iter().map(|c|c.euros).sum::<f64>(),self.garage_charge_total,self.charge_count()?)
        {
            return Err("invalid chronological garage charge total".into());
        }
        for (i,c) in self.charge.iter().enumerate() {
            if !c.valid() || (!owned[i]&&c.euros!=0.0) {
                return Err("invalid charge receipt frontier for unowned vehicle".into());
            }
            if let Some((proof,profiles))=garage {
                let tier=&profiles.tiers[i];
                if !accumulated_match(c.delivered_kwh*tier.price_per_kwh,c.euros,c.count) {
                    return Err("invalid frozen charge tariff".into());
                }
                // Purchased vehicle starts with base kWh. Additional energy
                // is either actual tariff-paid or actually installed from
                // the one validated paid storage source. No generic credit.
                let supplied=storage.map(|s|s.vehicles()[i]).unwrap_or_default();
                if !owned[i]&&supplied.count>0{return Err("storage supplied unowned vehicle".into());}
                let delivery_cap=tier.charge_kw*crate::global_supply::MAX_TICK_S/3600.*supplied.count as f64;
                if !delivery_cap.is_finite()||supplied.withdrawn-delivery_cap>accumulated_rounding(supplied.withdrawn,delivery_cap,supplied.count){
                    return Err("storage transfer exceeds frozen vehicle charge rate".into());
                }
                let initial=if owned[i]&&!profiles.energy_free_players(){tier.capacity_kwh}else{0.0};
                let upper=initial+c.delivered_kwh+supplied.installed;
                let count=c.count.checked_add(supplied.count).ok_or("fleet energy count overflow")?;
                let battery=proof.battery_kwh()[i];
                if !upper.is_finite()||if count==0{battery>initial}
                    else{battery-upper>accumulated_rounding(battery,upper,count)} {
                    return Err("garage battery exceeds proven purchase and delivered energy".into());
                }
            }
        }
        match garage {
            Some((proof,profiles)) if proof.matches_researched_profile(profiles,research)
                && matches!(profiles.face_resolution,SMALL_FACE_RESOLUTION|FINE_FACE_RESOLUTION|LARGE_FACE_RESOLUTION)
                && self.bindings.fleet.as_ref()==Some(&postcard::to_stdvec(profiles).map_err(|e|e.to_string())?) && &owned==proof.owned()
                && paid.to_bits()==proof.purchase_spent().to_bits()
                && self.garage_charge_total.to_bits()==proof.charge_spent().to_bits()=>Ok(()),
            None if storage.is_none()&&research==FleetResearchFactors::default()&&paid==0.0&&self.garage_charge_total==0.0
                && self.charge.iter().all(|c|c.last_confirmed_frame.is_none())=>Ok(()),
            _=>Err("garage state and exact paid receipts differ".into()),
        }
    }

    /// Station ownership is derived from the exact complete canonical paid
    /// rows, not a second mutable unlock state. Validate rank purchase order,
    /// selected frozen costs, sequence and actual source/time frontiers.
    /// A stage byte in a checkpoint never grants ownership by itself.
    fn validated_station(&self,selection:Option<&FrozenStationSelection>,research:Option<&GlobalResearch>,
        source:u64,frame:Option<u64>)->Result<Option<StationSnapshot>,String>{
        if self.bindings.station.as_deref()!=selection.map(FrozenStationSelection::frozen_bytes){
            return Err("foreign immutable selected station terms".into());
        }
        let Some(selection)=selection else{
            if self.orders.iter().any(|r|matches!(r.item,ExternalItem::Station{..})){
                return Err("paid station rows require explicit schema-5 profile".into());
            }
            return Ok(None);
        };
        let research=research.ok_or("actual station research owner missing")?;
        if !selection.matches_research(research)?{return Err("station prices differ from actual frozen research".into());}
        let frame=frame.ok_or("actual station ownership needs persisted world time")?;
        let mut state=StationSnapshot::base();
        let mut engineering_paid=false;
        for row in &self.orders{
            match row.item{
                ExternalItem::Research(n) if n==(ResearchNode{track:ResearchTrack::Engineering,level:1})=>{
                    engineering_paid=true;
                }
                ExternalItem::Station{target,source:paid_source,frame:paid_frame}=>{
                    if !engineering_paid||research.rank(ResearchTrack::Engineering)<1
                        ||target.predecessor()!=Some(state.stage)||selection.price(target).map(f64::to_bits)!=Some(row.euros.to_bits())
                        ||paid_source>source||paid_frame==0||paid_frame>frame
                        ||state.last_paid_frame.is_some_and(|f|paid_frame<=f)
                        ||state.last_paid_source.is_some_and(|s|paid_source<s){return Err("invalid paid station stage/order/terms/frontier".into());}
                    state.stage=target;state.last_paid_frame=Some(paid_frame);state.last_paid_source=Some(paid_source);
                }
                _=>{}
            }
        }
        Ok(Some(state))
    }
    pub(crate) fn station_stage(&self,selection:&FrozenStationSelection,research:&GlobalResearch,
        source:u64,frame:u64)->Result<StationStage,String>{
        self.validated_station(Some(selection),Some(research),source,Some(frame))?
            .map(|s|s.stage).ok_or_else(||"station capability unavailable".into())
    }
    /// Exact actual closed canonical Stage and its last proven paid order
    /// frontier. The wire producer cannot reconstruct this from an icon,
    /// selected model name, guessed revision, or displayed account balance.
    pub(crate) fn station_topology_frontier(&self,selection:&FrozenStationSelection,research:&GlobalResearch,
        source:u64,frame:u64)->Result<(StationStage,Option<(u64,u64)>),String>{
        let validated=self.validated_station(Some(selection),Some(research),source,Some(frame))?
            .ok_or("actual station capability unavailable")?;
        let paid=match (validated.stage,validated.last_paid_source,validated.last_paid_frame){
            (StationStage::Base,None,None)=>None,
            (StationStage::Workshop|StationStage::Hangar,Some(s),Some(f)) if f>0&&s<=source&&f<=frame=>Some((s,f)),
            _=>return Err("actual paid station order frontier differs".into()),
        };
        Ok((validated.stage,paid))
    }
    fn validated_jetpack(&self,profile:Option<&FrozenJetpackProfile>,record:Option<JetpackReserveRecord>,
        economy:&ForestEconomy,owned:&[usize],source:u64,frame:Option<u64>)->Result<Option<JetpackSnapshot>,String>{
        if self.bindings.jetpack!=profile.map(|p|p.frozen_bytes()){return Err("foreign immutable selected Jetpack terms".into());}
        let mut rows=self.orders.iter().filter(|r|matches!(r.item,ExternalItem::Jetpack{..}));
        let row=rows.next();if rows.next().is_some(){return Err("duplicate actual Jetpack purchase".into());}
        let Some(profile)=profile else{
            if row.is_some()||record.is_some(){return Err("Jetpack ownership/reserve without selected profile".into());}return Ok(None);
        };
        let frame=frame.ok_or("actual selected Jetpack needs confirmed world time")?;
        match (row,record){
            (None,None)=>{}, // selected but not bought: no reserve
            (Some(order),Some(record))=>{
                let ExternalItem::Jetpack{prerequisite,source:paid_source,frame:paid_frame}=order.item else{unreachable!()};
                ConfirmedJetpackReserve::from_confirmed_record(profile,record).map_err(str::to_string)?;
                if order.euros.to_bits()!=profile.price().to_bits()||!jetpack_prerequisite_valid(economy,owned,prerequisite)
                    ||paid_source>source||paid_frame==0||paid_frame>frame
                    ||record.ignition_sequence>frame.saturating_sub(paid_frame).saturating_mul(4096)
                    ||paid_frame==frame&&(record.reserve_bits!=profile.reserve_capacity_s().to_bits()||record.ignition_sequence!=0){
                    return Err("invalid paid Jetpack amount/prerequisite/reserve/frontier".into());
                }
            }
            _=>return Err("actual Jetpack owned state and its sole paid row differ".into()),
        }
        Ok(Some(JetpackSnapshot{version:1,terms:profile.frozen_bits(),local:record}))
    }
    /// Mint a private full-spend proof only after every domain state agrees
    /// with the complete corresponding keyed paid records, not a subtotal
    /// asserted by the caller or a subset of the recorded purchases.
    fn prove(
        &self,industry:Option<&IndustryState>,research:Option<&GlobalResearch>,
        garage:Option<(&ValidatedGarageLedger,&FleetProfiles)>,fleet_research:FleetResearchFactors,station:Option<&FrozenStationSelection>,
        jetpack_profile:Option<&FrozenJetpackProfile>,jetpack:Option<JetpackReserveRecord>,economy:&ForestEconomy,owned:&[usize],
        source:u64,frame:Option<u64>,
    )->Result<(ValidatedExternalSpend,Option<StationSnapshot>,Option<JetpackSnapshot>),String> {
        if self.pending.is_some() {return Err("unsettled external admission cannot be checkpointed".into());}
        if let Some(state)=industry {self.check_domain_frontier(state.checkpoint_order_frontier())?;}
        if let Some(state)=research {self.check_domain_frontier(state.checkpoint_order_frontier())?;}
        let industry_rows=industry.map(IndustryState::paid_orders).unwrap_or_default();
        if industry_rows.len()!=self.confirmed_industry_order_count()
            || industry_rows.iter().any(|&r|!self.confirmed_industry_order(r))
        {
            return Err("industry state not equal to full canonical external order ledger".into());
        }
        let research_rows:Vec<_>=research.map(|r|r.paid_orders().collect()).unwrap_or_default();
        if research_rows.len()!=self.confirmed_rank_order_count()
            || research_rows.iter().any(|&r|!self.confirmed_rank_order(r))
        {
            return Err("research state not equal to full canonical external order ledger".into());
        }
        self.reconcile_garage(garage,fleet_research,industry.and_then(IndustryState::storage_power_evidence))?;
        let stage=self.validated_station(station,research,source,frame)?;
        let jetpack=self.validated_jetpack(jetpack_profile,jetpack,economy,owned,source,frame)?;
        let total=self.orders.iter().map(|r|r.euros).sum::<f64>()+self.garage_charge_total;
        if !total.is_finite()||total<0.0 {return Err("external spend overflow".into());}
        Ok((ValidatedExternalSpend {total,addition_count:self.charge_count()?.checked_add(self.orders.len() as u64+14).ok_or("external count overflow")?},stage,jetpack))
    }
    fn snapshot(&self,source_frontier:u64)->Result<LedgerSnapshot,String> {
        if self.pending.is_some() {return Err("cannot persist unsettled external admission".into());}
        Ok(LedgerSnapshot {schema:LEDGER_SCHEMA,world:self.world,forest:self.forest.clone(),
            source_frontier,admitted:self.admitted,orders:self.orders.clone(),charge:self.charge,garage_charge_total:self.garage_charge_total})
    }
    fn restore_snapshot(s:&LedgerSnapshot,world:WorldIdentity,forest:&ForestWorldIdentity,source:u64,profiles:&ExtendedProfiles)->Result<Self,String> {
        if s.schema!=LEDGER_SCHEMA||s.world!=world||&s.forest!=forest||s.source_frontier!=source
            || s.orders.len()>MAX_ORDERS+usize::from(profiles.jetpack.is_some())||!s.garage_charge_total.is_finite()||s.garage_charge_total<0.0
        {
            return Err("foreign or invalid external ledger snapshot".into());
        }
        if s.admitted[0]==Some(0)||s.admitted[1].is_some() {
            return Err("invalid or unauthenticated external admission frontier".into());
        }
        let mut ledger=Self::empty(world,forest,profiles)?;
        ledger.admitted=s.admitted;
        for &order in &s.orders {
            ledger.check_record(order)?;
            ledger.insert_record(order);
        }
        ledger.charge=s.charge;
        ledger.garage_charge_total=s.garage_charge_total;
        if ledger.charge.iter().any(|c|!c.valid())
            || !accumulated_match(ledger.charge.iter().map(|c|c.euros).sum(),ledger.garage_charge_total,ledger.charge_count()?)
        {
            return Err("invalid external charge frontier".into());
        }
        // Detached only; the validated domain snapshots must still close
        // all of these typed rows before any wallet or Session is published.
        Ok(ledger)
    }
}
#[cfg(test)]
mod paid_order_index_regressions {
    use super::*;
    use crate::{
        global_automation::{RobotId,RobotKind,MAX_ROBOTS},
        global_supply::{BuildingId,BuildKind,OrderId,MAX_BUILDINGS},
        layout::{ForestLayout,ForestLayoutSettings},
        terrain::ForestTerrain,
    };

    fn fixture()->(WorldIdentity,ForestWorldIdentity,ExtendedProfiles){
        let terrain=ForestTerrain::new(42,2000.).unwrap();
        let layout=ForestLayout::new(&terrain,ForestLayoutSettings::default()).unwrap();
        let profile=global_save_adapter::global_save_profile(&terrain,&layout,0.15).unwrap();
        let balance=include_str!("../../assets/balancing.toml");
        let day=include_str!("../../assets/campaign-profiles/standard.toml");
        let profiles=ExtendedProfiles{
            industry:Some(IndustrySettings::from_toml(balance).unwrap()),
            industry_environment:Some(FrozenIndustryEnvironment::from_toml(balance,day).unwrap()),
            research:Some(FrozenResearchProfile::from_toml(day).unwrap()),
            fleet:Some(FleetProfiles::from_toml(balance).unwrap().for_global_field(profile.face_resolution()).unwrap()),
            progress_stats:false,world_time:true,configured_heat:false,storage_power:false,
            normal_scene:None,station:None,jetpack:None,network_industry_topology_v15:false,
            network_hd_scene:None,local_split:false,paged_ground:false,
        };
        (WorldIdentity{epoch:3,profile:7},profile.identity().clone(),profiles)
    }
    fn research_row(seq:u32,node:ResearchNode,euros:f64)->PaidRank{
        PaidRank{order:global_research::OrderId{player:0,seq},node,euros}
    }
    fn building_row(seq:u32,id:u32,euros:f64)->PaidIndustryOrder{
        PaidIndustryOrder{order:OrderId{player:0,seq},item:IndustryItem::Building{id:BuildingId(id),kind:BuildKind::Speicher},euros}
    }
    fn robot_row(seq:u32,id:u32,euros:f64)->PaidIndustryOrder{
        PaidIndustryOrder{order:OrderId{player:0,seq},item:IndustryItem::Robot{id:RobotId(id),kind:RobotKind::Small},euros}
    }
    fn append(ledger:&mut SharedExternalLedger,record:PaidOrder){
        // Test the actual insertion mechanics, NOT a paid gameplay proof.
        ledger.admitted[0]=Some(record.order.seq);
        ledger.check_record(record).unwrap();
        ledger.insert_record(record);
    }

    #[test]
    fn full_paid_history_lookup_and_detached_restore_exact_order_price_bits(){
        let(world,forest,profiles)=fixture();
        let mut ledger=SharedExternalLedger::empty(world,&forest,&profiles).unwrap();
        assert_eq!((ledger.confirmed_industry_order_count(),ledger.confirmed_rank_order_count()),(0,0));
        // Interleave distinct categories and retained denied-admission gaps.
        let mut seq=1u32;
        let ranks:Vec<_>=global_research::all_nodes().map(|node|{
            let row=research_row(seq,node,180.7+f64::from(seq));seq+=2;
            append(&mut ledger,PaidOrder::research(row));row
        }).collect();
        let mut industry=Vec::new();
        for id in 1..=MAX_BUILDINGS.max(MAX_ROBOTS) {
            if id<=MAX_BUILDINGS {
                let row=building_row(seq,id as u32,1200.1+f64::from(seq));seq+=2;
                append(&mut ledger,PaidOrder::industry(row));industry.push(row);
            }
            if id<=MAX_ROBOTS {
                let row=robot_row(seq,id as u32,2200.2+f64::from(seq));seq+=2;
                append(&mut ledger,PaidOrder::industry(row));industry.push(row);
            }
        }
        assert_eq!(ledger.confirmed_industry_order_count(),MAX_BUILDINGS+MAX_ROBOTS);
        assert_eq!(ledger.confirmed_rank_order_count(),ranks.len());
        assert_eq!(ledger.order_index.positions.len(),industry.len()+ranks.len());
        assert_eq!(ledger.order_index.items.len(),ledger.orders.len());
        assert_eq!(ledger.order_index.ordered_total.to_bits(),ledger.orders.iter().map(|r|r.euros).sum::<f64>().to_bits());
        let bytes=postcard::to_stdvec(&ledger.snapshot(19).unwrap()).unwrap();
        let snapshot:LedgerSnapshot=postcard::from_bytes(&bytes).unwrap();
        let mut restored=SharedExternalLedger::restore_snapshot(&snapshot,world,&forest,19,&profiles).unwrap();
        assert_eq!(postcard::to_stdvec(&restored.snapshot(19).unwrap()).unwrap(),bytes);
        for source in [&ledger,&restored]{
            assert_eq!(source.confirmed_industry_order_count(),industry.len());
            assert_eq!(source.confirmed_rank_order_count(),ranks.len());
            for &row in &industry {
                assert!(source.confirmed_industry_order(row));
                assert!(!source.confirmed_industry_order(PaidIndustryOrder{euros:f64::from_bits(row.euros.to_bits()+1),..row}));
                assert!(!source.confirmed_industry_order(PaidIndustryOrder{order:OrderId{player:1,..row.order},..row}));
            }
            for &row in &ranks {
                assert!(source.confirmed_rank_order(row));
                assert!(!source.confirmed_rank_order(PaidRank{euros:f64::from_bits(row.euros.to_bits()+1),..row}));
            }
            let row=industry[0];
            let IndustryItem::Building{id,..}=row.item else{panic!("fixture building")};
            // Same order, ID and money but different building kind must fail.
            assert!(!source.confirmed_industry_order(PaidIndustryOrder{item:IndustryItem::Building{id,kind:BuildKind::Pipeline{from:BuildingId(2)}},..row}));
            let rank=ranks[0];
            assert!(!source.confirmed_rank_order(PaidRank{node:ResearchNode::new(rank.node.track,2),..rank}));
        }
        // Detached restore reconstructs the live index; future inserts still
        // participate in the same canonical ordered history and typed counts.
        restored.admitted[0]=Some(seq);
        let vehicle=PaidOrder{order:SharedOrderId{player:0,seq},item:ExternalItem::Vehicle(0),euros:profiles.fleet.as_ref().unwrap().tiers[0].price};
        restored.check_record(vehicle).unwrap();restored.insert_record(vehicle);
        assert_eq!(restored.confirmed_industry_order_count(),industry.len());
        assert_eq!(restored.confirmed_rank_order_count(),ranks.len());
        assert!(restored.order_index.contains_exact(&restored.orders,vehicle));
    }

    #[test]
    fn duplicate_stale_and_overflow_rejections_never_mutate_paid_indexes(){
        let(world,forest,profiles)=fixture();
        let mut ledger=SharedExternalLedger::empty(world,&forest,&profiles).unwrap();
        let original=PaidOrder::industry(building_row(1,1,1.0));
        append(&mut ledger,original);
        ledger.admitted[0]=Some(3);
        let before=postcard::to_stdvec(&ledger.snapshot(19).unwrap()).unwrap();
        let duplicate_item=PaidOrder::industry(building_row(3,1,2.0));
        let duplicate_order=PaidOrder::industry(robot_row(1,1,3.0));
        assert!(ledger.check_record(duplicate_item).is_err());
        assert!(ledger.check_record(duplicate_order).is_err());
        assert_eq!(postcard::to_stdvec(&ledger.snapshot(19).unwrap()).unwrap(),before);
        assert_eq!(ledger.confirmed_industry_order_count(),1);
        assert!(ledger.order_index.contains_exact(&ledger.orders,original));
        for invalid in [duplicate_item,duplicate_order]{
            let mut snapshot:LedgerSnapshot=postcard::from_bytes(&before).unwrap();
            snapshot.orders.push(invalid);
            assert!(SharedExternalLedger::restore_snapshot(&snapshot,world,&forest,19,&profiles).is_err());
        }
        // The preflight uses exactly canonical chronological additions.
        let mut ledger=SharedExternalLedger::empty(world,&forest,&profiles).unwrap();
        append(&mut ledger,PaidOrder::industry(building_row(1,1,f64::MAX)));
        ledger.admitted[0]=Some(2);
        assert!(ledger.check_record(PaidOrder::industry(building_row(2,2,f64::MAX))).is_err());
        assert_eq!(ledger.order_index.ordered_total.to_bits(),f64::MAX.to_bits());
        assert_eq!(ledger.confirmed_industry_order_count(),1);
    }
}

/// Every charge uses exactly one distinct global authority frame. Checking
/// only the largest frame is insufficient: every sorted prefix of known
/// per-tier deadlines must fit inside the available global frames.
fn validate_charge_frames(charge:&[ChargeFrontier;5])->Result<u64,String> {
    if charge.iter().any(|c|!c.valid()) {return Err("invalid charge frontier".into());}
    let mut ends:Vec<_>=charge.iter().filter_map(|c|c.last_confirmed_frame.map(|f|(f,c.count))).collect();
    ends.sort_unstable();
    let mut count=0u64;
    let mut previous=0;
    for (frame,n) in ends {
        count=count.checked_add(n).ok_or("garage charge count overflow")?;
        if frame<=previous||count>frame {return Err("duplicate or impossible confirmed charge frame frontier".into());}
        previous=frame;
    }
    Ok(count)
}
struct ValidatedExternalSpend {total:f64,addition_count:u64}

/// One exact derivation from the validated paid mutable research state.
/// Rank zero/no section returns identity, never modifies immutable catalog.
pub(crate) fn paid_research_machine_factors(research:Option<&GlobalResearch>)->Result<FleetResearchFactors,String>{
    match research{
        None=>Ok(FleetResearchFactors::default()),
        Some(state)=>{let e=state.effects();FleetResearchFactors::new(e.machine_storage_capacity,e.machine_drive_efficiency)}
    }
}
/// In the separately selected paged robot-power domain, the existing paid
/// Engineering factor reduces genuine robot draw rather than nonexistent
/// player batteries. Vehicle ledger/pose terms remain rank-zero, including
/// the Host/Gast V6 envelope. Historical profiles retain exact old semantics.
pub(crate) fn paid_fleet_factors_for_profiles(profiles:&ExtendedProfiles,research:Option<&GlobalResearch>)->Result<FleetResearchFactors,String>{
    if profiles.paged_robot_research_selected(){Ok(FleetResearchFactors::default())}
    else{paid_research_machine_factors(research)}
}
/// V6 wire car terms are the immutable base range. Until ranks have their
/// real peer-proven effect version, only an actual local Solo fleet may use
/// nonidentity Engineering. Do not silently downgrade a saved paid rank.
fn validate_machine_mode(mode:AuthorityMode,profiles:&ExtendedProfiles,factors:FleetResearchFactors)->Result<(),String>{
    if factors==FleetResearchFactors::default(){return Ok(());}
    if mode!=AuthorityMode::NormalSolo{return Err("Engineering fleet ranks require local Solo until V6 rank support".into());}
    factors.validate(profiles.fleet.as_ref().ok_or("Engineering rank requires actual frozen fleet")?)
}
pub(crate) fn paid_research_heat_factors(research:Option<&GlobalResearch>)->Result<ResearchHeatFactors,String>{
    match research {
        None=>Ok(ResearchHeatFactors::default()),
        Some(state)=>{let effects=state.effects();ResearchHeatFactors::new(effects.normal_heat,effects.plasma_process)}
    }
}

/// Exact same detached tool restore + one *proven* external total. The
/// chronological live wallet can differ by roundoff from separate sums;
/// preserve exact saved bits while validating both independently.
fn restore_wallet(
    context:&CheckpointContext<'_>,forest:&ForestSave,proof:&ValidatedExternalSpend,configured_heat:bool,
)->Result<LoadedGlobal,String> {
    let prepared=global_save_adapter::prepare_global_restore_for_extended(
        context.profile,forest,context.asset_root,configured_heat,
    )?;
    restore_prepared_wallet(context,forest,proof,prepared)
}
fn restore_prepared_wallet(
    context:&CheckpointContext<'_>,forest:&ForestSave,proof:&ValidatedExternalSpend,
    mut prepared:global_save_adapter::PreparedGlobalRestore,
)->Result<LoadedGlobal,String> {
    prepared.economy=restore_typed_wallet(&prepared.economy,&prepared.owned,prepared.selected,
        &forest.wallet,None,proof)?;
    prepared.finish(context.profile,forest)
}
/// Actual opaque ledger proof, same exact chronological arithmetic for both
/// selected storage representations. Compact restores the paid correction
/// from the original persisted frontier, never a new zero accumulator.
fn restore_typed_wallet(
    economy:&ForestEconomy,owned:&[usize],selected:usize,wallet:&crate::save::ForestWallet,
    compact_area:Option<(u64,u64)>,proof:&ValidatedExternalSpend,
)->Result<ForestEconomy,String>{
    if compact_area.is_some_and(|bits|bits.0!=wallet.paid_area_m2.to_bits()){
        return Err("typed compact wallet area frontier differs from metadata".into());
    }
    let total=wallet.spent;
    let tools=economy.persisted_tool_subtotal(owned,selected)?;
    let external=proof.total;
    let expected=tools+external;
    if !accumulated_match(total,expected,proof.addition_count)||total<0.0 {
        return Err("wallet not equal to tool ledger plus typed external spend".into());
    }
    let candidates=if external==0.0 {
        if !near_money(total,tools) {return Err("tool-only wallet mismatch".into());}
        [(total,0.0),(total,0.0)]
    } else {[(tools,total-tools),(total-external,external)]};
    for (tool_part,external_part) in candidates {
        if !tool_part.is_finite()||!external_part.is_finite()||tool_part<0.0||external_part<0.0
            || !near_money(tool_part,tools)
            || (external_part-external).abs()>accumulated_rounding(total,expected,proof.addition_count)
            || (tool_part+external_part).to_bits()!=total.to_bits()
        {continue;}
        let candidate=match compact_area{
            Some(bits)=>economy.detached_compact_tool_restore(bits,tool_part,owned,selected),
            None=>economy.detached_tool_restore(wallet.paid_area_m2,tool_part,owned,selected),
        };
        let Ok(mut detached)=candidate else {continue;};
        if external_part>0.0 && restore_detached_debit(&mut detached,external_part).is_err(){continue;}
        if detached.persistence_terms().2.to_bits()!=total.to_bits(){continue;}
        return Ok(detached);
    }
    Err("typed external wallet cannot be restored exactly and affordably".into())
}

/// Explicit immutable capabilities for NEW extended sessions. No enabling a
/// missing historical section on restore. Selected campaign/fleet profiles
/// must come from the already frozen authoritative configuration.
#[derive(Clone,Debug)]
pub(crate) struct FrozenIndustryEnvironment {
    catalogue_version:u32,
    scanner_range_m:f64,
    daylight:DaylightTerms,
}
#[derive(Clone,Debug,Deserialize,Serialize)]
struct DaylightTerms{tageslaenge_s:f64,achsenneigung_grad:f64,startphase:f64}
impl FrozenIndustryEnvironment {
    pub(crate) fn from_toml(balance:&str,day_profile:&str)->Result<Self,String>{
        #[derive(Deserialize)]struct Snow{scanner_reichweite_m:f64}
        #[derive(Deserialize)]struct Balance{eisschichten:Snow}
        #[derive(Deserialize)]struct Campaign{tag_nacht:DaylightTerms}
        #[derive(Deserialize)]struct Day{kampagne:Campaign}
        let b:Balance=toml::from_str(balance).map_err(|e|e.to_string())?;
        let d:Day=toml::from_str(day_profile).map_err(|e|e.to_string())?;
        // Current native E235 sky deliberately uses the tracked compiled
        // Standard E126 terms. Until its owner transports arbitrary frozen
        // terms to both cameras, fail closed rather than show a different
        // sun than the actual paid solar economy.
        let standard:Day=toml::from_str(include_str!("../../assets/campaign-profiles/standard.toml")).map_err(|e|e.to_string())?;
        let selected=&d.kampagne.tag_nacht;let visual=&standard.kampagne.tag_nacht;
        if selected.tageslaenge_s.to_bits()!=visual.tageslaenge_s.to_bits()
            ||selected.achsenneigung_grad.to_bits()!=visual.achsenneigung_grad.to_bits()
            ||selected.startphase.to_bits()!=visual.startphase.to_bits(){
            return Err("industrie day/night must match exact currently installed native sky".into());
        }
        let result=Self{catalogue_version:global_supply::GAS_CATALOG_VERSION,
            scanner_range_m:b.eisschichten.scanner_reichweite_m,daylight:d.kampagne.tag_nacht};
        result.frozen_bytes()?;
        Ok(result)
    }
    fn frozen_bytes(&self)->Result<Vec<u8>,String>{
        if self.catalogue_version!=global_supply::GAS_CATALOG_VERSION||!self.scanner_range_m.is_finite()||self.scanner_range_m<=0.0{
            return Err("invalid actual frozen gas/scanner profile".into());
        }
        let (seconds,declination,phase)=self.daylight_terms();
        industry_daylight::DaylightCycle::from_terms(seconds,declination,phase,bevy::math::DVec3::Z,
            f64::from(crate::global_world_time::WORLD_TICK_HZ)).map_err(str::to_string)?;
        postcard::to_stdvec(&(self.catalogue_version,self.scanner_range_m,&self.daylight)).map_err(|e|e.to_string())
    }
    pub(crate) fn daylight_terms(&self)->(f64,f64,f64){
        (self.daylight.tageslaenge_s,self.daylight.achsenneigung_grad,self.daylight.startphase)
    }
    pub(crate) fn sun_direction(&self,forest:&ForestWorldIdentity,phase_tick:u64)->Result<bevy::math::DVec3,String>{
        let (seconds,declination,phase)=self.daylight_terms();
        let home=bevy::math::DVec3::from_array(forest.layout.origin_direction);
        let cycle=industry_daylight::DaylightCycle::from_terms(seconds,declination,phase,home,
            f64::from(crate::global_world_time::WORLD_TICK_HZ)).map_err(str::to_string)?;
        Ok(cycle.instant(phase_tick).direction_to_sun)
    }
    pub(crate) fn effective_scanner_range(&self,factor:f64,forest:&ForestWorldIdentity)->Result<f64,String>{
        let range=if factor==1.0{self.scanner_range_m}else{self.scanner_range_m*factor};
        if !factor.is_finite()||factor<1.0||!range.is_finite()||range<=0.0||range>std::f64::consts::PI*forest.radius_m{
            return Err("actual gas scanner range not representable".into());
        }
        Ok(range)
    }
}
/// Actual immutable selected normal scene. Created only from the same
/// deterministic terrain/starting plot and the real verified original HD
/// bank token from the actual runtime asset root. These are frozen profile
/// terms, NOT new mutable checkpoint state or a second scene owner.
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct FrozenNormalSceneTerms {
    homebase:Vec<u8>,tree_profile:u64,tree_source:&'static str,other_source:&'static str,
    robot_tracks:Option<FrozenRobotTrackProfile>,
}
impl FrozenNormalSceneTerms {
    pub(crate) fn verified(terrain:&crate::terrain::ForestTerrain,layout:&crate::layout::ForestLayout,
        start:bevy::math::DVec3,asset_root:&Path,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank)->Result<Self,String>{
        if !plan.matches_spawn(terrain,layout,start)||!bank.matches_root(asset_root){
            return Err("foreign normal Homebase placement or verified HD asset root".into());
        }
        let tree_profile=bank.profile_tag().filter(|v|*v!=0).ok_or("actual HD bank is not valid")?;
        let tree_source=bank.source_commit();let other_source=bank.original_other_commit();
        let homebase=plan.frozen_selection_bytes();
        if homebase.is_empty()||homebase.len()>12*1024||tree_source.len()!=40||other_source.len()!=40{
            return Err("invalid bounded frozen normal scene terms".into());
        }
        Ok(Self{homebase,tree_profile,tree_source,other_source,robot_tracks:None})
    }
    pub(crate) fn homebase_selection(&self)->&[u8]{&self.homebase}
    pub(crate) fn tree_profile_tag(&self)->u64{self.tree_profile}
    pub(crate) fn robot_track_profile(&self)->Option<&FrozenRobotTrackProfile>{self.robot_tracks.as_ref()}
    pub(crate) fn with_robot_tracks(mut self,root:&Path,source:&VerifiedRobotTrackSource)->Result<Self,String>{
        if self.robot_tracks.is_some()||!source.matches_root(root)||!source.current(){return Err("foreign or repeated original robot track selection".into());}
        self.robot_tracks=Some(source.profile().clone());Ok(self)
    }
    pub(crate) fn frozen_bytes(&self)->Result<Vec<u8>,String>{
        if let Some(tracks)=self.robot_tracks.as_ref(){
            // Explicit new original-source terms, not a mutable checkpoint
            // section. Existing None branch retains exactly its v1 tuple.
            postcard::to_stdvec(&("forest-original-homebase-owner-hd-robot-tracks-v2",self.homebase.as_slice(),self.tree_profile,
                self.tree_source,self.other_source,tracks.frozen_bytes()?)).map_err(|e|e.to_string())
        }else{
            postcard::to_stdvec(&("forest-original-homebase-owner-hd-v1",self.homebase.as_slice(),self.tree_profile,
                self.tree_source,self.other_source)).map_err(|e|e.to_string())
        }
    }
}
#[derive(Clone)]
pub struct ExtendedProfiles {
    pub industry:Option<IndustrySettings>,
    pub(crate) industry_environment:Option<FrozenIndustryEnvironment>,
    pub research:Option<FrozenResearchProfile>,
    pub fleet:Option<FleetProfiles>,
    pub progress_stats:bool,
    pub world_time:bool,
    pub configured_heat:bool, // explicit new E266 capability, never legacy migration
    pub(crate) storage_power:bool, // explicit new schema-4 Solo capability
    pub(crate) normal_scene:Option<FrozenNormalSceneTerms>, // immutable separate selected Solo profile
    pub(crate) station:Option<FrozenStationSelection>, // explicit schema-5 normal scene + actual Solo Fleet
    pub(crate) jetpack:Option<FrozenJetpackProfile>, // explicit schema-7 selected Solo only
    // Explicit actual matching-build compact Host/Guest topology profile.
    // Never inferred from a packet, slot filename or legacy checkpoint.
    pub(crate) network_industry_topology_v15:bool,
    // Independently selected original HD on-foot compact network only.
    pub(crate) network_hd_scene:Option<FrozenNormalSceneTerms>,
    pub(crate) local_split:bool,
    pub(crate) paged_ground:bool, // explicit separate durable/wire role only
}
/// One explicit selected actual source check, shared by prepared native
/// selection and detached identity validation. No fallback to old models.
pub(crate) fn load_verified_generator_terms(root:&Path)->Result<FrozenGasGeneratorTerms,String>{
    let source=VerifiedPinnedAsset::verify(root,GAS_GENERATOR_MODEL_PATH,GAS_GENERATOR_MODEL_BYTES,GAS_GENERATOR_MODEL_GIT_BLOB)?;
    let terms=FrozenGasGeneratorTerms::load(root)?;
    if !source.matches_root(root)||!source.unchanged(){return Err("actual selected generator source changed".into());}
    Ok(terms)
}
impl ExtendedProfiles{
    pub(crate) fn paged_robot_research_selected(&self)->bool{
        self.paged_ground&&self.industry.as_ref().is_some_and(IndustrySettings::robot_power_enabled)
            &&self.robot_track_profile().is_some()&&self.fleet.as_ref().is_some_and(FleetProfiles::energy_free_players)
    }
    pub(crate) fn generator_terms(&self)->Option<FrozenGasGeneratorTerms>{self.industry.as_ref().and_then(IndustrySettings::generator_terms)}
    /// Original combined V17/V19 share the one HD scene, Station, Fleet,
    /// Tracks, Jetpack, compact storage and mandatory topology. A partial
    /// overlap of V15/V16 and a packet-selected generator remain invalid.
    fn hd_combined_components_selected(&self)->bool{
        self.network_industry_topology_v15&&self.normal_scene.is_none()
            &&self.network_hd_scene.as_ref().is_some_and(|s|s.robot_track_profile().is_some())
            &&self.station.is_some()&&self.industry.is_some()&&self.industry_environment.is_some()
            &&self.fleet.is_some()&&self.research.is_some()&&self.jetpack.is_some()&&self.storage_power
            &&self.world_time&&self.configured_heat&&self.progress_stats
    }
    /// Generator-inclusive matching-build profile is explicitly V19 and
    /// requires the selected E288 robot-only allocation / energy-free Fleet.
    pub(crate) fn hd_combined_generator_network_selected(&self)->bool{
        self.hd_combined_components_selected()&&self.generator_terms().is_some()
            &&self.industry.as_ref().is_some_and(IndustrySettings::robot_power_enabled)
            &&self.fleet.as_ref().is_some_and(FleetProfiles::energy_free_players)
    }
    pub(crate) fn hd_combined_network_selected(&self)->bool{
        self.hd_combined_components_selected()&&(self.generator_terms().is_none()||self.hd_combined_generator_network_selected())
    }
    pub(crate) fn robot_track_profile(&self)->Option<&FrozenRobotTrackProfile>{
        if self.hd_combined_network_selected(){self.network_hd_scene.as_ref().and_then(FrozenNormalSceneTerms::robot_track_profile)}
        else{self.normal_scene.as_ref().and_then(FrozenNormalSceneTerms::robot_track_profile)}
    }
}
#[derive(PartialEq)]
struct FrozenBindings {
    industry:Option<Vec<u8>>,industry_environment:Option<Vec<u8>>,research:Option<Vec<u8>>,fleet:Option<Vec<u8>>,
    progress_stats:bool,world_time:bool,configured_heat:bool,storage_power:bool,normal_scene:Option<Vec<u8>>,
    station:Option<Vec<u8>>,jetpack:Option<Vec<u8>>,network_industry_topology_v15:bool,network_hd_scene:Option<Vec<u8>>,local_split:bool,
}
impl FrozenBindings {
    fn new(profiles:&ExtendedProfiles)->Result<Self,String> {
        if (profiles.progress_stats || profiles.industry.is_some() || profiles.fleet.is_some() || profiles.configured_heat||profiles.jetpack.is_some())
            && !profiles.world_time {
            return Err("extended timed capabilities require confirmed world time".into());
        }
        if profiles.industry.is_some()!=profiles.industry_environment.is_some(){
            return Err("industry needs actual frozen gas/scanner/daylight profile".into());
        }
        let combined_network=profiles.hd_combined_network_selected();
        if profiles.local_split&&!profiles.hd_combined_generator_network_selected(){return Err("local split requires exact generator-enabled combined source".into());}
        if !combined_network&&profiles.network_industry_topology_v15&&(!profiles.world_time||profiles.industry.is_none()
            ||profiles.normal_scene.is_some()||profiles.station.is_some()||profiles.storage_power||profiles.jetpack.is_some()){
            return Err("mandatory V15 requires actual non-HD timed network industry terms".into());
        }
        if !combined_network&&profiles.network_hd_scene.is_some()&&(!profiles.world_time||!profiles.progress_stats||!profiles.configured_heat
            ||profiles.research.is_none()||profiles.industry.is_some()||profiles.fleet.is_some()||profiles.normal_scene.is_some()
            ||profiles.station.is_some()||profiles.storage_power||profiles.jetpack.is_some()||profiles.network_industry_topology_v15){
            return Err("selected HD network requires exact timed configured on-foot tools/research/stats only".into());
        }
        if profiles.storage_power&&(!profiles.world_time||profiles.industry.is_none()||profiles.fleet.is_none()){
            return Err("storage power needs actual timed industry and fleet".into());
        }
        let combined_station=profiles.station.is_some()&&profiles.industry.is_some()&&profiles.storage_power;
        if profiles.generator_terms().is_some()&&!profiles.hd_combined_generator_network_selected()&&(!combined_station||profiles.normal_scene.is_none()
            ||profiles.robot_track_profile().is_none()||profiles.fleet.is_none()||profiles.jetpack.is_none()||profiles.research.is_none()
            ||!profiles.world_time||!profiles.progress_stats||!profiles.configured_heat
            ||profiles.network_industry_topology_v15||profiles.network_hd_scene.is_some()){
            return Err("selected gas generator requires actual compact Solo or explicitly verified combined robot-power V19 profile".into());
        }
        if !combined_network&&profiles.robot_track_profile().is_some()&&(!combined_station||profiles.fleet.is_none()||profiles.jetpack.is_none()
            ||profiles.research.is_none()||!profiles.world_time||!profiles.progress_stats||!profiles.configured_heat
            ||profiles.network_industry_topology_v15||profiles.network_hd_scene.is_some()){
            return Err("selected original robot tracks need explicit combined timed Solo Station/Industry/Fleet/Storage/Jetpack with configured tools".into());
        }
        if !combined_network&&profiles.network_hd_scene.as_ref().and_then(FrozenNormalSceneTerms::robot_track_profile).is_some(){
            return Err("selected original robot tracks have no network profile".into());
        }
        if profiles.normal_scene.is_some()&&(!profiles.world_time||!profiles.progress_stats||profiles.research.is_none()
            ||profiles.fleet.is_some()!=profiles.station.is_some()
            ||(profiles.industry.is_some()||profiles.storage_power)&&!combined_station){
            return Err("selected normal scene requires exact timed Solo tools/research/stats, station+Fleet, or explicit combined station+industry+storage".into());
        }
        if let Some(station)=profiles.station.as_ref(){
            let normal=(if combined_network{profiles.network_hd_scene.as_ref()}else{profiles.normal_scene.as_ref()})
                .ok_or("actual station requires original normal scene")?;
            let research=profiles.research.as_ref().ok_or("actual station requires actual Engineering research")?;
            if !station.matches_plan_bytes(normal.homebase_selection())||!station.matches_frozen_research(&research.frozen_identity_bytes()?)
                ||profiles.fleet.is_none()||(profiles.industry.is_some()||profiles.storage_power)&&!combined_station{
                return Err("station requires exact original selected plan/prices and actual Solo Fleet consumer".into());
            }
        }
        Ok(Self {
            industry:profiles.industry.as_ref().map(IndustrySettings::frozen_identity_bytes).transpose()?,
            industry_environment:profiles.industry_environment.as_ref().map(FrozenIndustryEnvironment::frozen_bytes).transpose()?,
            research:profiles.research.as_ref().map(FrozenResearchProfile::frozen_identity_bytes).transpose()?,
            fleet:profiles.fleet.as_ref().map(|fleet| {
                fleet.validate()?;
                if !matches!(fleet.face_resolution,SMALL_FACE_RESOLUTION|FINE_FACE_RESOLUTION|LARGE_FACE_RESOLUTION) {
                    return Err("extended profile cannot migrate legacy fleet raster".into());
                }
                postcard::to_stdvec(fleet).map_err(|e|e.to_string())
            }).transpose()?,
            progress_stats:profiles.progress_stats,world_time:profiles.world_time,configured_heat:profiles.configured_heat,storage_power:profiles.storage_power,
            normal_scene:profiles.normal_scene.as_ref().map(FrozenNormalSceneTerms::frozen_bytes).transpose()?,
            station:profiles.station.as_ref().map(|s|s.frozen_bytes().to_vec()),
            jetpack:profiles.jetpack.map(FrozenJetpackProfile::frozen_bytes),network_industry_topology_v15:profiles.network_industry_topology_v15,
            network_hd_scene:profiles.network_hd_scene.as_ref().map(FrozenNormalSceneTerms::frozen_bytes).transpose()?,local_split:profiles.local_split,
        })
    }
}
fn checksum(bytes:&[u8])->u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325,|h,&b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}
/// Frozen profile identity used only in the extended mode. Bind the real old
/// base digest, explicit capability presence and exact frozen terms. Do not
/// include mutable purchased levels, Garage state, wallet or elapsed time.
pub fn extended_network_profile(
    context:&CheckpointContext<'_>,economy:&ForestEconomy,profiles:&ExtendedProfiles,
)->Result<u64,String> {
    Ok(validated_extended_identity(context,economy,profiles)?.fingerprint())
}
/// Build the same opaque immutable identity the real bridge/transport
/// rechecks against its actual wallet and base-world terms. One digest
/// implementation, no independently guessed extended profile integer.
pub(crate) fn validated_extended_identity(
    context:&CheckpointContext<'_>,economy:&ForestEconomy,profiles:&ExtendedProfiles,
)->Result<ExtendedProfileIdentity,String> {
    if profiles.network_industry_topology_v15||profiles.network_hd_scene.is_some(){return Err("selected mandatory V15 or HD scene requires explicit compact network identity".into());}
    if profiles.generator_terms().is_some(){return Err("selected original gas generator requires explicit compact Solo storage identity".into());}
    if profiles.robot_track_profile().is_some(){return Err("selected original robot tracks require explicit compact Solo storage identity".into());}
    validated_extended_identity_terms(context,economy,profiles)
}
/// Shared base terms for the actual typed compact-network constructor only.
/// Mandatory V15 is salted AFTER the compact network identity, never an
/// unsalted public legacy/Solo alternative. All old digest bytes unchanged.
fn validated_extended_identity_terms(
    context:&CheckpointContext<'_>,economy:&ForestEconomy,profiles:&ExtendedProfiles,
)->Result<ExtendedProfileIdentity,String>{
    if profiles.fleet.as_ref().is_some_and(|fleet|fleet.face_resolution!=context.profile.face_resolution()){
        return Err("extended Fleet raster differs from actual selected frozen world".into());
    }
    let binding=FrozenBindings::new(profiles)?;
    if let Some(expected)=profiles.generator_terms(){
        if load_verified_generator_terms(context.asset_root)?.frozen_identity_bytes()?!=expected.frozen_identity_bytes()?{
            return Err("actual selected generator terms changed at profile/root validation".into());
        }
    }
    // Same exact frozen typed fleet selected into the profile digest; no
    // fallback tier table or mutable wallet/catalog/guest pose input. V6
    // base capacities remain exact until a real researched network proof.
    let fleet_wire_terms=profiles.fleet.as_ref().map(|fleet|->Result<[crate::transport::FrozenTierTerms;5],String>{
        let mut terms=Vec::with_capacity(5);
        for p in &fleet.tiers {
            let tier=crate::transport::FleetTier::from_profile_id(&p.id).ok_or("invalid frozen fleet wire tier")?;
            // Ground vehicles cannot climb under power. Optional road suspension
            // supplies only the envelope for their real ballistic tyre gap.
            let wire_clearance_m=fleet.road_suspension(tier.index()).map_or(p.max_altitude_m,|s|s.max_hop_m);
            terms.push(crate::transport::FrozenTierTerms{tier,travel_speed_m_s:p.travel_speed_m_s,max_altitude_m:wire_clearance_m,
                capacity_kwh:if fleet.energy_free_players(){0.0}else{p.capacity_kwh},can_heat:p.can_heat(),width_m:p.width_m,aim_m:p.aim_m,
                front_fan_m:p.front_fan_m,front_lead_m:p.front_lead_m,front_z_m:p.front_z_m,aux_y_m:p.aux_y_m,aux_z_m:p.aux_z_m,
                cessna_flight:if tier==crate::transport::FleetTier::Cessna{fleet.cessna_flight().map(|f|[f.pitch_limit_rad,f.bank_limit_rad,f.ground_tilt_limit_rad,f.landing_tilt_limit_rad])}else{None}});
        }
        terms.try_into().map_err(|_|"invalid frozen fleet wire tier count".into())
    }).transpose()?;
    // Keep raw pricing terms for exact typed debit, but bind actual site
    // recipe, scanner and daylight to the opaque industry network identity.
    // No-industry capability bytes remain unchanged.
    let industry_identity=binding.industry.as_ref().zip(binding.industry_environment.as_ref())
        .map(|(pricing,environment)|{
            // Exact false capability identity bytes retained. Schema-4
            // power contract has its own explicit immutable domain tag.
            if binding.storage_power&&binding.station.is_some(){
                // The exact combined profile deliberately has its own terms
                // domain before sealing the immutable normal/station bytes.
                // Serde supports arrays only up to 32 bytes. Postcard's
                // fixed tuple/byte-array representation is exactly these
                // raw u8 bytes followed by the two serialized terms, with
                // no slice-length prefix. Preserve the intended domain and
                // leave the two already valid legacy branches untouched.
                postcard::to_stdvec(&(pricing,environment)).map(|terms|{
                    let mut bytes=b"forest-normal-station-industry-storage-v1".to_vec();
                    bytes.extend(terms);bytes
                })
            }else if binding.storage_power{postcard::to_stdvec(&(b"forest-industry-storage-power-v1",pricing,environment))}
            else{postcard::to_stdvec(&(b"forest-industry-environment-v1",pricing,environment))}
                .map_err(|e|e.to_string())
        }).transpose()?;
    if let Some(environment)=profiles.industry_environment.as_ref(){
        environment.effective_scanner_range(1.0,context.profile.identity())?;
        environment.sun_direction(context.profile.identity(),0)?;
    }
    let identity=ExtendedProfileIdentity::from_validated_frozen_terms(
        context.profile,economy,context.story_settings,
        industry_identity.as_deref(),binding.research.as_deref(),binding.fleet.as_deref(),
        binding.progress_stats,binding.world_time,binding.configured_heat,fleet_wire_terms,
    )?;
    // Distinct combined network token applies its own original scene,
    // station, Jetpack and topology salt AFTER compact-network storage;
    // taking the older Solo salt here would silently drop the fleet wire.
    if profiles.hd_combined_network_selected(){return Ok(identity);}
    let identity=match (binding.normal_scene.as_deref(),binding.station.as_deref()){
        (Some(scene),Some(station))=>identity.with_normal_station_scene(scene,station),
        (Some(scene),None)=>identity.with_normal_scene(scene),
        (None,None)=>Ok(identity),
        _=>Err("station identity requires original selected normal scene".into()),
    }?;
    match binding.jetpack.as_deref(){Some(terms)=>identity.with_jetpack_solo_terms(terms),None=>Ok(identity)}
}
/// Redundant bounded stage marker: authoritative ownership/spend is the
/// canonical shared ledger. This independent V5 section must exactly equal
/// the derived paid stage and its last genuine source/frame. Currently the
/// stage is only publishable at neutral original joint state; moving joint
/// persistence is a later true native consumer, not guessed on restore.
#[derive(Clone,Copy,Debug,Eq,PartialEq,Serialize,Deserialize)]
struct StationSnapshot{version:u16,stage:StationStage,last_paid_source:Option<u64>,last_paid_frame:Option<u64>}
impl StationSnapshot{
    fn base()->Self{Self{version:1,stage:StationStage::Base,last_paid_source:None,last_paid_frame:None}}
}
#[derive(Clone,Debug,Serialize,Deserialize)]
struct GarageSnapshot {
    version:u32,face_resolution:u32,
    owned:[bool;5],battery:[f64;5],paid:f64,charge_cost:f64,
}
impl GarageSnapshot {
    fn capture(proof:&ValidatedGarageLedger,profiles:&FleetProfiles,research:FleetResearchFactors)->Result<Self,String>{
        if !proof.matches_researched_profile(profiles,research)||!matches!(profiles.face_resolution,SMALL_FACE_RESOLUTION|FINE_FACE_RESOLUTION|LARGE_FACE_RESOLUTION) {
            return Err("foreign garage proof profile".into());
        }
        Ok(Self {version:profiles.version,face_resolution:profiles.face_resolution,
            owned:*proof.owned(),battery:*proof.battery_kwh(),paid:proof.purchase_spent(),charge_cost:proof.charge_spent()})
    }
    fn restore(&self,profiles:&FleetProfiles,research:FleetResearchFactors)->Result<ValidatedGarageLedger,String>{
        profiles.validate_researched_garage_ledger(
            self.version,self.face_resolution,self.owned,self.battery,self.paid,self.charge_cost,research,
        )
    }
}
/// One optional outer envelope. The core is the exact existing bounded
/// Mandatory selected schema-7 section, also when the pack is unbought.
/// Exact original frozen bits are redundant cross-check and support bounded
/// reserve successor validation; local actor record is absent until paid.
#[derive(Clone,Copy,Debug,Eq,PartialEq,Serialize,Deserialize)]
struct JetpackSnapshot{version:u16,terms:[u64;8],local:Option<JetpackReserveRecord>}
/// V1/V2 payload including the FULL actual wallet. Old public decode/write
/// rejects schema 3; no downgrade strips the typed paid proofs.
pub struct ExtendedCheckpoint {
    core:GlobalCheckpoint,
    ledger:LedgerSnapshot,
    industry:Option<Vec<u8>>,
    research:Option<Vec<u8>>,
    garage:Option<GarageSnapshot>,
    stats:Option<Vec<u8>>,
    time:Option<WorldTimeSnapshot>,
    storage_power:Option<StoragePowerSnapshot>,
    station:Option<StationSnapshot>,jetpack:Option<JetpackSnapshot>,
}
/// The one existing typed external domain payload, independent of the
/// physical Frost storage representation. No second mutable authority.
struct ExtendedSections {
    ledger:LedgerSnapshot,
    industry:Option<Vec<u8>>,
    research:Option<Vec<u8>>,
    garage:Option<GarageSnapshot>,
    stats:Option<Vec<u8>>,
    time:Option<WorldTimeSnapshot>,
    storage_power:Option<StoragePowerSnapshot>,
    station:Option<StationSnapshot>,jetpack:Option<JetpackSnapshot>,
}
#[derive(Clone,Copy)]
struct ExtendedSectionsRead<'a> {
    ledger:&'a LedgerSnapshot,
    industry:Option<&'a [u8]>,
    research:Option<&'a [u8]>,
    garage:Option<&'a GarageSnapshot>,
    stats:Option<&'a [u8]>,
    time:Option<WorldTimeSnapshot>,
    storage_power:Option<&'a StoragePowerSnapshot>,
    station:Option<StationSnapshot>,jetpack:Option<JetpackSnapshot>,
}
impl ExtendedSections {
    fn read(&self)->ExtendedSectionsRead<'_>{
        ExtendedSectionsRead{ledger:&self.ledger,industry:self.industry.as_deref(),
            research:self.research.as_deref(),garage:self.garage.as_ref(),stats:self.stats.as_deref(),
            time:self.time,storage_power:self.storage_power.as_ref(),station:self.station,jetpack:self.jetpack}
    }
}
impl ExtendedCheckpoint {
    fn sections(&self)->ExtendedSectionsRead<'_>{
        ExtendedSectionsRead{ledger:&self.ledger,industry:self.industry.as_deref(),
            research:self.research.as_deref(),garage:self.garage.as_ref(),stats:self.stats.as_deref(),
            time:self.time,storage_power:self.storage_power.as_ref(),station:self.station,jetpack:self.jetpack}
    }
    fn from_sections(core:GlobalCheckpoint,sections:ExtendedSections)->Self{
        let ExtendedSections{ledger,industry,research,garage,stats,time,storage_power,station,jetpack}=sections;
        Self{core,ledger,industry,research,garage,stats,time,storage_power,station,jetpack}
    }
}
pub struct ExtendedLoaded {
    pub core:LoadedGlobalCheckpoint,
    pub ledger:SharedExternalLedger,
    pub industry:Option<IndustryState>,
    pub research:Option<GlobalResearch>,
    pub garage:Option<ValidatedGarageLedger>,
    pub stats:Option<GlobalProgressStats>,
    pub time:Option<crate::global_world_time::GlobalWorldTime>,
    pub(crate) jetpack:Option<JetpackReserveRecord>,
}
pub struct ExtendedCapture<'a> {
    pub ledger:&'a SharedExternalLedger,
    pub industry:Option<&'a IndustryState>,
    pub research:Option<&'a GlobalResearch>,
    pub garage:Option<&'a ValidatedGarageLedger>,
    pub stats:Option<&'a GlobalProgressStats>,
    /// Live validated fixed time owner, not a guessed phase from wall clock.
    pub time:Option<&'a crate::global_world_time::GlobalWorldTime>,
    pub(crate) jetpack:Option<JetpackReserveRecord>,
}
pub trait ExtendedCaptureAuthority: IndustryAuthority+ResearchAuthority+ProgressAuthority {}
impl<T:IndustryAuthority+ResearchAuthority+ProgressAuthority> ExtendedCaptureAuthority for T {}

fn sections_match(
    profiles:&ExtendedProfiles,industry:bool,research:bool,garage:bool,stats:bool,time:bool,
)->bool {
    industry==profiles.industry.is_some() && research==profiles.research.is_some()
        && garage==profiles.fleet.is_some() && stats==profiles.progress_stats
        && time==profiles.world_time && (!stats||time)
}
/// Capture one real authority frame, including exact typed spending proof.
/// The existing canonical Story/Object/Network validators are reused after
/// the detached wallet has been fully reconstructed, before any file writer.
pub fn capture_extended_checkpoint(
    context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,owner:&impl ExtendedCaptureAuthority,
    frost:&FrostSurface,economy:&ForestEconomy,story:&GlobalStoryAdapter,
    replica:Option<&ReplicaSnapshot>,objects:&GlobalObjectMarks,parts:ExtendedCapture<'_>,
    witness:&impl ExtendedSceneWitness,
)->Result<ExtendedCheckpoint,String> {
    let identity=validated_extended_identity(context,economy,profiles)?;
    let actual_profile=identity.fingerprint();
    let world=parts.ledger.world;
    let frontier=story.last_source_sequence();
    let (sections,proof)=capture_extended_sections(context,profiles,owner,frost,economy,story,
        replica.map(|r|r.world),&identity,parts,witness)?;
    let marks=objects.snapshot();
    let marks=if marks.entries.is_empty()&&marks.revision==0{None}else{Some(marks)};
    let core=global_checkpoint::capture_checkpoint_payload_for_extended(
        context,frost,economy,story,replica,marks,actual_profile,profiles.configured_heat,
    )?;
    let expected=match replica {
        Some(_)=>CheckpointExpectation::host(Some(world),frontier),
        None=>CheckpointExpectation {authority:AuthorityExpectation::Solo,minimum_source_sequence:frontier},
    };
    let loaded=restore_wallet(context,core.forest(),&proof,profiles.configured_heat)?;
    global_checkpoint::restore_checkpoint_structure(context,&core,expected,loaded,actual_profile)?;
    Ok(ExtendedCheckpoint::from_sections(core,sections))
}

/// Same real typed external authority witnesses for legacy and explicitly
/// selected Compact storage. Callers must mint the opaque actual immutable
/// identity first and pass the real (not guessed) network world, if any.
fn capture_extended_sections(
    context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,owner:&impl ExtendedCaptureAuthority,
    frost:&FrostSurface,economy:&ForestEconomy,story:&GlobalStoryAdapter,
    replica_world:Option<WorldIdentity>,identity:&ExtendedProfileIdentity,parts:ExtendedCapture<'_>,
    witness:&impl ExtendedSceneWitness,
)->Result<(ExtendedSections,ValidatedExternalSpend),String> {
    if context.sandbox||economy.sandbox()||!sections_match(profiles,parts.industry.is_some(),
        parts.research.is_some(),parts.garage.is_some(),parts.stats.is_some(),parts.time.is_some())
    {return Err("extended checkpoint capability/normal-mode mismatch".into());}
    identity.validate_base(context.profile,economy,context.story_settings)?;
    if identity.industry_topology_v15()!=profiles.network_industry_topology_v15
        ||profiles.network_industry_topology_v15&&replica_world.is_none(){
        return Err("foreign mandatory V15 actual Host capture profile".into());
    }
    let combined_network=profiles.hd_combined_network_selected();
    let generator=profiles.generator_terms().filter(|_|profiles.hd_combined_generator_network_selected())
        .map(FrozenGasGeneratorTerms::frozen_identity_bytes).transpose()?;
    if identity.hd_combined_network_terms().is_some()!=combined_network
        ||identity.hd_combined_generator_network_terms()!=generator.as_deref()||identity.local_split_selected()!=profiles.local_split
        ||identity.paged_ground_selected()!=profiles.paged_ground{
        return Err("foreign combined HD checkpoint profile/generator terms".into());
    }
    let hd_selection=profiles.network_hd_scene.as_ref().map(|s|(s.homebase_selection(),s.tree_profile_tag()));
    if identity.hd_network_scene_selection()!=hd_selection||hd_selection.is_some()&&replica_world.is_none(){
        return Err("foreign mandatory original HD actual Host capture profile".into());
    }
    let actual_profile=identity.fingerprint();
    let world=parts.ledger.world;
    let frontier=story.last_source_sequence();
    let expected_mode=if replica_world.is_some(){AuthorityMode::NormalHost}else{AuthorityMode::NormalSolo};
    if ResearchAuthority::mode(owner)!=expected_mode||ProgressAuthority::mode(owner)!=expected_mode
        ||!combined_network&&(profiles.normal_scene.is_some()||profiles.jetpack.is_some())&&expected_mode!=AuthorityMode::NormalSolo
        || !std::ptr::eq(IndustryAuthority::frost(owner),frost)
        || ResearchAuthority::available_team_balance(owner).to_bits()!=economy.balance().to_bits()
        || ProgressAuthority::available_team_balance(owner).to_bits()!=economy.balance().to_bits()
        || world.profile!=actual_profile||parts.ledger.forest!=*context.profile.identity()
        || parts.ledger.bindings!=FrozenBindings::new(profiles)?
        || IndustryAuthority::world_identity(owner)!=world
        || IndustryAuthority::forest_identity(owner)!=context.profile.identity()
        || IndustryAuthority::confirmed_frontier(owner)!=frontier
        || ResearchAuthority::world_identity(owner)!=world
        || ResearchAuthority::forest_identity(owner)!=context.profile.identity()
        || ResearchAuthority::confirmed_frontier(owner)!=frontier
        || ProgressAuthority::world_identity(owner)!=world
        || ProgressAuthority::forest_identity(owner)!=context.profile.identity()
        || ProgressAuthority::confirmed_source_sequence(owner)!=frontier
        || ProgressAuthority::paid_area_m2(owner).to_bits()!=economy.area().to_bits()
        || replica_world.is_some_and(|r|r!=world)
    {
        return Err("mixed extended capture world/profile/source frontier".into());
    }
    if let Some((state,profile))=parts.industry.zip(profiles.industry.as_ref()) {
        if state.frozen_identity_bytes()?!=profile.frozen_identity_bytes()? {
            return Err("captured industry profile differs from extended immutable terms".into());
        }
        // Exact same pointer-bound live frost as the core wallet/checkpoint.
        // Each physical authored footprint/link and the full candidate set
        // must agree before the snapshot is encoded or published.
        state.validate_checkpoint_geometry_links(
            |id,ground|witness.confirmed_saved_field(id,ground,frost),
            |b,links,rows|witness.confirmed_saved_building_links(b,links,rows,frost),
            |id,kind,ground|witness.confirmed_robot(id,kind,ground),
            |rows|witness.confirmed_saved_topology(rows,frost),
        )?;
        if expected_mode!=AuthorityMode::NormalSolo&&!state.robots().robots().is_empty()
            &&!(expected_mode==AuthorityMode::NormalHost&&combined_network&&profiles.robot_track_profile().is_some()
                &&witness.confirmed_robot_support_profile(context.profile.identity(),profiles.robot_track_profile())){
            return Err("robot ownership requires actual local Solo or selected combined HD original Host".into());
        }
        if !witness.confirmed_saved_robot_topology(state.robots().robots(),state.supply().buildings(),frost){
            return Err("actual saved robot topology/route witness unavailable".into());
        }
    }
    if let Some((state,profile))=parts.research.zip(profiles.research.as_ref()) {
        if state.frozen_identity_bytes()?!=profile.frozen_identity_bytes()? {
            return Err("captured research profile differs from extended immutable terms".into());
        }
    }
    let machine=paid_fleet_factors_for_profiles(profiles,parts.research)?;
    if profiles.paged_robot_research_selected(){
        parts.industry.ok_or("selected paid robot industry missing")?
            .validate_robot_efficiency(parts.research.map_or(1.,|r|r.effects().machine_drive_efficiency))?;
    }
    validate_machine_mode(expected_mode,profiles,machine)?;
    validate_scanner_rank(parts.research,profiles,context.profile.identity(),witness)?;
    validate_robot_rank(parts.research,profiles,expected_mode,context.profile.identity(),witness)?;
    let storage_power=parts.industry.map(IndustryState::storage_power_snapshot).transpose()?.flatten();
    if profiles.storage_power!=storage_power.is_some()||profiles.storage_power&&expected_mode!=AuthorityMode::NormalSolo&&!combined_network{
        return Err("storage power capture requires exact actual Solo capability".into());
    }
    let time=parts.time.map(|t|t.snapshot());
    let (proof,station,jetpack)=parts.ledger.prove(parts.industry,parts.research,parts.garage.zip(profiles.fleet.as_ref()),machine,
        profiles.station.as_ref(),profiles.jetpack.as_ref(),parts.jetpack,economy,&tool_indices(economy),frontier,time.map(|t|t.confirmed_frame))?;
    if let Some((stage,selection))=station.zip(profiles.station.as_ref()){
        if !witness.confirmed_saved_station(stage.stage,selection,frost){
            return Err("actual selected paid station geometry/neutral support witness unavailable".into());
        }
        if let Some(industry)=parts.industry{
            let read=CombinedStationIndustryRead::new(world,frontier,time.ok_or("actual combined world time missing")?.confirmed_frame,
                stage.stage,selection,industry,frost);
            if !witness.confirmed_combined_station_industry(&read)||!witness.confirmed_live_combined_station_industry(&read){
                return Err("actual combined original station/industry candidate and live publication proof unavailable".into());
            }
        }
    }
    if economy.research_heat_factors()!=paid_research_heat_factors(parts.research)? {
        return Err("actual effective heat does not match the confirmed paid research ranks".into());
    }
    if let Some(t)=time {
        t.validate(actual_profile).map_err(str::to_string)?;
        if let Some(industry)=parts.industry {
            if industry.last_tick().unwrap_or(0)!=t.confirmed_frame {
                return Err("industry tick differs from confirmed world time".into());
            }
        }
        if ProgressAuthority::frame_clock(owner).tick!=t.confirmed_frame {
            return Err("extended world-time/confirmed owner frame mismatch".into());
        }
        if parts.ledger.charge.iter().any(|c|c.last_confirmed_frame.is_some_and(|f| f>t.confirmed_frame)) {
            return Err("garage charge receipt beyond confirmed world time".into());
        }
    } else if parts.ledger.charge.iter().any(|c|c.last_confirmed_frame.is_some()) {
        return Err("extended charging requires persisted actual frame frontier".into());
    }
    let sections=ExtendedSections {
        ledger:parts.ledger.snapshot(frontier)?,
        industry:parts.industry.map(|s|s.capture_chunk(owner)).transpose()?,
        research:parts.research.map(|s|s.capture_chunk(owner)).transpose()?,
        garage:parts.garage.zip(profiles.fleet.as_ref()).map(|(p,f)|GarageSnapshot::capture(p,f,machine)).transpose()?,
        stats:parts.stats.map(|s|s.capture_chunk(owner)).transpose()?,time,storage_power,station,jetpack,
    };
    Ok((sections,proof))
}

fn encode_optional<T:Serialize>(v:Option<&T>)->Result<Vec<u8>,String> {
    v.map(postcard::to_stdvec).transpose().map(|v|v.unwrap_or_default()).map_err(|e|e.to_string())
}
fn encode_required<T:Serialize>(v:&T)->Result<Vec<u8>,String> {postcard::to_stdvec(v).map_err(|e|e.to_string())}
fn decode_required<'a,T:Deserialize<'a>>(bytes:&'a [u8])->Result<T,String> {
    if bytes.is_empty(){return Err("missing required extended section".into());}
    let (value,rest)=postcard::take_from_bytes::<T>(bytes).map_err(|e|e.to_string())?;
    if !rest.is_empty(){return Err("trailing extended section bytes".into());}
    Ok(value)
}
fn decode_optional<'a,T:Deserialize<'a>>(bytes:&'a [u8])->Result<Option<T>,String> {
    if bytes.is_empty(){Ok(None)}else{decode_required(bytes).map(Some)}
}
/// Bounded, checksummed schema 3, not a separate file writer. Only an
/// explicitly captured typed envelope (or validated successor) is encodable.
pub fn encode_extended_checkpoint(cp:&ExtendedCheckpoint)->Result<Vec<u8>,String> {
    let core=global_checkpoint::encode_checkpoint_payload(&cp.core)?;
    encode_extended_frame(&core,cp.sections(),global_checkpoint::GLOBAL_CHECKPOINT_MAGIC,MAX_FILE_BYTES)
}
fn encode_extended_frame(core:&[u8],cp:ExtendedSectionsRead<'_>,magic:[u8;8],max_core_bytes:usize)->Result<Vec<u8>,String> {
    let ledger=encode_required(cp.ledger)?;
    let garage=encode_optional(cp.garage)?;
    let time=encode_optional(cp.time.as_ref())?;
    let storage=encode_optional(cp.storage_power)?;
    let station=encode_optional(cp.station.as_ref())?;
    let jetpack=encode_optional(cp.jetpack.as_ref())?;
    let mut sections:Vec<&[u8]>=vec![
        core,&ledger,cp.industry.unwrap_or(&[]),cp.research.unwrap_or(&[]),
        &garage,cp.stats.unwrap_or(&[]),&time,
    ];
    let mut limits=vec![max_core_bytes,MAX_LEDGER_BYTES,MAX_INDUSTRY_BYTES,MAX_RESEARCH_BYTES,
        MAX_GARAGE_BYTES,MAX_STATS_BYTES,MAX_TIME_BYTES];
    let schema=if cp.jetpack.is_some(){JETPACK_EXTENDED_SCHEMA}else{match (cp.storage_power.is_some(),cp.station.is_some()){
        (true,true)=>COMBINED_STATION_EXTENDED_SCHEMA,
        (true,false)=>STORAGE_EXTENDED_SCHEMA,
        (false,true)=>STATION_EXTENDED_SCHEMA,
        (false,false)=>EXTENDED_SCHEMA,
    }};
    if cp.jetpack.is_some(){
        if jetpack.is_empty(){return Err("missing required selected Jetpack state".into());}
        // New V7 uses fixed storage, station and Jetpack slots. Old V3-V6
        // layouts, optional slots and bytes remain exactly as before.
        sections.extend([storage.as_slice(),station.as_slice(),jetpack.as_slice()]);
        limits.extend([MAX_STORAGE_POWER_BYTES,MAX_STATION_BYTES,MAX_JETPACK_BYTES]);
    }else{
        if cp.ledger.orders.len()>MAX_ORDERS||cp.ledger.orders.iter().any(|r|matches!(r.item,ExternalItem::Jetpack{..})){
            return Err("old checkpoint cannot contain an actual Jetpack purchase".into());
        }
        if cp.storage_power.is_some(){
            if storage.is_empty(){return Err("missing required storage evidence".into());}
            sections.push(&storage);limits.push(MAX_STORAGE_POWER_BYTES);
        }
        if cp.station.is_some(){
            if station.is_empty(){return Err("missing required station stage".into());}
            sections.push(&station);limits.push(MAX_STATION_BYTES);
        }
    }
    if sections[0].is_empty()||sections[1].is_empty()
        || sections.iter().zip(limits).any(|(b,max)|b.len()>max){
        return Err("extended section exceeds codec bounds".into());
    }
    let mut payload=Vec::with_capacity(sections.len()*8+sections.iter().map(|b|b.len()).sum::<usize>());
    for b in &sections{payload.extend((b.len() as u64).to_le_bytes());}
    for b in sections{payload.extend(b);}
    let mut bytes=Vec::with_capacity(FRAME_HEADER+payload.len());
    bytes.extend(magic);
    bytes.extend(schema.to_le_bytes());
    bytes.extend((payload.len() as u64).to_le_bytes());
    bytes.extend(checksum(&payload).to_le_bytes());
    bytes.extend(payload);
    Ok(bytes)
}
fn u64_at(bytes:&[u8],i:usize)->u64 {
    u64::from_le_bytes(bytes[i..i+8].try_into().expect("bounded framing"))
}
pub(crate) fn parse_extended(bytes:&[u8])->Result<ExtendedCheckpoint,String> {
    let frame=parse_extended_frame(bytes,global_checkpoint::GLOBAL_CHECKPOINT_MAGIC,MAX_FILE_BYTES,MAX_EXTENDED_BYTES)?;
    let core=global_checkpoint::decode_checkpoint_payload(frame.core())?;
    Ok(ExtendedCheckpoint::from_sections(core,frame.decode_sections()?))
}
/// Bounded borrowed frame; first validate all lengths/checksum, then the
/// selected actual core before any typed domain allocations. Old decode
/// order is retained.
struct ExtendedFrameRead<'a>{
    sections:[&'a [u8];SECTION_COUNT+3],
    storage:bool,
    station:bool,
    jetpack:bool,
}
impl ExtendedFrameRead<'_>{
    fn core(&self)->&[u8]{self.sections[0]}
    fn decode_sections(self)->Result<ExtendedSections,String>{
        let Self{sections,storage,station,jetpack}=self;
        let chunk=|i:usize|if sections[i].is_empty(){None}else{Some(sections[i].to_vec())};
        let ledger:LedgerSnapshot=decode_required(sections[1])?;
        if !jetpack&&(ledger.orders.len()>MAX_ORDERS||ledger.orders.iter().any(|r|matches!(r.item,ExternalItem::Jetpack{..}))){
            return Err("old extended schema cannot carry a Jetpack order".into());
        }
        Ok(ExtendedSections{
            ledger,industry:chunk(2),research:chunk(3),
            garage:decode_optional(sections[4])?,stats:chunk(5),time:decode_optional(sections[6])?,
            storage_power:if storage{Some(decode_required(sections[7])?)}else{None},
            station:if station{Some(decode_required(sections[if jetpack{8}else{7+storage as usize}])?)}else{None},
            jetpack:if jetpack{Some(decode_required(sections[9])?)}else{None},
        })
    }
}
fn parse_extended_frame(bytes:&[u8],magic:[u8;8],max_core_bytes:usize,max_total_bytes:usize)
    ->Result<ExtendedFrameRead<'_>,String>{
    if bytes.len()<FRAME_HEADER+SECTION_HEADER||bytes.len()>max_total_bytes
        ||bytes[..8]!=magic{
        return Err("not an explicit extended checkpoint".into());
    }
    let schema=u16::from_le_bytes(bytes[8..10].try_into().unwrap());
    let (mut storage,mut station,jetpack)=match schema{EXTENDED_SCHEMA=>(false,false,false),STORAGE_EXTENDED_SCHEMA=>(true,false,false),
        STATION_EXTENDED_SCHEMA=>(false,true,false),COMBINED_STATION_EXTENDED_SCHEMA=>(true,true,false),JETPACK_EXTENDED_SCHEMA=>(true,true,true),
        _=>return Err("unsupported extended checkpoint schema".into())};
    let section_header=SECTION_HEADER+8*(storage as usize+station as usize+jetpack as usize);
    let payload=&bytes[FRAME_HEADER..];
    if payload.len()<section_header{return Err("truncated extended section header".into());}
    if u64_at(bytes,10)!=payload.len() as u64||u64_at(bytes,18)!=checksum(payload) {
        return Err("extended checkpoint checksum/length mismatch".into());
    }
    let mut limits=vec![max_core_bytes,MAX_LEDGER_BYTES,MAX_INDUSTRY_BYTES,MAX_RESEARCH_BYTES,
        MAX_GARAGE_BYTES,MAX_STATS_BYTES,MAX_TIME_BYTES];
    if storage{limits.push(MAX_STORAGE_POWER_BYTES);}
    if station{limits.push(MAX_STATION_BYTES);}
    if jetpack{limits.push(MAX_JETPACK_BYTES);}
    let mut previous=section_header;
    let mut sections:[&[u8];SECTION_COUNT+3]=[&[];SECTION_COUNT+3];
    for (i,max) in limits.into_iter().enumerate() {
        let n=u64_at(payload,i*8);
        if n>max as u64 {return Err("oversized extended checkpoint section".into());}
        let end=previous.checked_add(n as usize).ok_or("extended length overflow")?;
        if end>payload.len(){return Err("truncated extended section".into());}
        sections[i]=&payload[previous..end];
        previous=end;
    }
    if previous!=payload.len(){return Err("trailing extended checkpoint data".into());}
    if sections[0].is_empty(){return Err("missing required extended core section".into());}
    if jetpack{
        if sections[9].is_empty(){return Err("missing mandatory selected Jetpack section".into());}
        storage=!sections[7].is_empty();station=!sections[8].is_empty();
    }else if storage&&station&&(sections[7].is_empty()||sections[8].is_empty()){
        return Err("missing required combined station or storage section".into());
    }
    Ok(ExtendedFrameRead{sections,storage,station,jetpack})
}

#[cfg(test)]
mod mixed_framing_regressions{
    use super::*;
    fn frame(magic:[u8;8],schema:u16,sections:&[&[u8]])->Vec<u8>{
        let mut payload=Vec::new();
        for b in sections{payload.extend((b.len() as u64).to_le_bytes());}
        for b in sections{payload.extend_from_slice(b);}
        let mut bytes=Vec::new();bytes.extend(magic);bytes.extend(schema.to_le_bytes());
        bytes.extend((payload.len() as u64).to_le_bytes());bytes.extend(checksum(&payload).to_le_bytes());
        bytes.extend(payload);bytes
    }
    #[test]
    fn selected_jetpack_frame_is_separate_and_requires_its_fixed_section(){
        for magic in [global_checkpoint::GLOBAL_CHECKPOINT_MAGIC,*b"FRGLBCEX"]{
            let core:[&[u8];7]=[b"c",b"l",b"i",b"r",b"g",b"p",b"t"];
            for storage in [false,true]{for station in [false,true]{
                let mut sections=core.to_vec();
                sections.push(if storage{b"S"}else{b""});sections.push(if station{b"W"}else{b""});sections.push(b"J");
                let bytes=frame(magic,JETPACK_EXTENDED_SCHEMA,&sections);
                let accepted=parse_extended_frame(&bytes,magic,1024,4096).unwrap();
                assert_eq!((accepted.storage,accepted.station,accepted.jetpack),(storage,station,true));
                assert_eq!(accepted.sections[9],b"J");
                assert!(parse_extended_frame(&frame(magic,COMBINED_STATION_EXTENDED_SCHEMA,&sections),magic,1024,4096).is_err());
                sections[9]=b"";
                assert!(parse_extended_frame(&frame(magic,JETPACK_EXTENDED_SCHEMA,&sections),magic,1024,4096).is_err());
            }}
        }
    }
    #[test]
    fn distinct_legacy_and_combined_section_layouts(){
        // Framing only: synthetic bytes never pretend to be a valid wallet,
        // station or storage checkpoint. Typed domain proofs remain separate.
        for magic in [global_checkpoint::GLOBAL_CHECKPOINT_MAGIC,*b"FRGLBCEX"]{
            let core:[&[u8];7]=[b"c",b"l",b"i",b"r",b"g",b"p",b"t"];
            for (schema,storage,station) in [(EXTENDED_SCHEMA,false,false),(STORAGE_EXTENDED_SCHEMA,true,false),
                (STATION_EXTENDED_SCHEMA,false,true),(COMBINED_STATION_EXTENDED_SCHEMA,true,true)]{
                let mut sections=core.to_vec();
                if storage{sections.push(b"S");}if station{sections.push(b"W");}
                let bytes=frame(magic,schema,&sections);
                let accepted=parse_extended_frame(&bytes,magic,1024,4096).unwrap();
                assert_eq!((accepted.storage,accepted.station),(storage,station));
                assert_eq!(accepted.sections[..sections.len()],sections[..]);
                if station{assert_eq!(accepted.sections[7+storage as usize],b"W");}
                if storage{assert_eq!(accepted.sections[7],b"S");}
                if storage&&station{
                    for missing in [7,8]{
                        let mut incomplete=sections.clone();incomplete[missing]=b"";
                        let wrong=frame(magic,schema,&incomplete);
                        assert!(parse_extended_frame(&wrong,magic,1024,4096).is_err());
                    }
                    let mislabeled=frame(magic,STATION_EXTENDED_SCHEMA,&sections);
                    assert!(parse_extended_frame(&mislabeled,magic,1024,4096).is_err());
                }
            }
        }
    }
}

/// Borrowed exact canonical combined-domain candidate. This holds the one
/// actual selected station terms and actual typed industry rows; neither
/// the native witness nor the codec can grant a second owner or extra debit.
pub(crate) struct CombinedStationIndustryRead<'a>{
    pub(crate) world:WorldIdentity,pub(crate) source_sequence:u64,pub(crate) confirmed_frame:u64,
    pub(crate) stage:StationStage,pub(crate) selection:&'a FrozenStationSelection,
    pub(crate) buildings:&'a std::collections::BTreeMap<global_supply::BuildingId,global_supply::Building>,
    pub(crate) robots:&'a std::collections::BTreeMap<crate::global_automation::RobotId,crate::global_automation::Robot>,
    pub(crate) fields:&'a std::collections::BTreeMap<global_supply::GasFieldId,bevy::math::DVec3>,
    pub(crate) frost:&'a FrostSurface,
    pub(crate) generator_terms:Option<FrozenGasGeneratorTerms>, // actual immutable selected industry terms, transient read only
}
impl<'a> CombinedStationIndustryRead<'a>{
    pub(crate) fn new(world:WorldIdentity,source_sequence:u64,confirmed_frame:u64,stage:StationStage,
        selection:&'a FrozenStationSelection,industry:&'a IndustryState,frost:&'a FrostSurface)->Self{
        Self{world,source_sequence,confirmed_frame,stage,selection,buildings:industry.supply().buildings(),
            robots:industry.robots().robots(),fields:industry.supply().revealed_fields(),frost,generator_terms:industry.generator_terms()}
    }
}
/// Actual restore scene witnesses, not a synthetic "all clear" placement or
/// a previous rendered pose. Outer world/layout have already been selected.
pub trait ExtendedSceneWitness {
    fn confirmed_field(&self,id:global_supply::GasFieldId,ground:bevy::math::DVec3)->bool;
    fn confirmed_building(&self,b:&global_supply::Building,link:Option<bevy::math::DVec3>)->bool;
    fn confirmed_robot(&self,id:crate::global_automation::RobotId,kind:crate::global_automation::RobotKind,ground:bevy::math::DVec3)->bool;
    /// Save/restore must use the exact candidate (not rendered/live old)
    /// frost under the real discovered anchor and entire authored footprint.
    /// No legacy terrain-only witness proves that frost clearance.
    fn confirmed_saved_field(&self,_id:global_supply::GasFieldId,_ground:bevy::math::DVec3,_frost:&FrostSurface)->bool{false}
    fn confirmed_saved_building(&self,_b:&global_supply::Building,_link:Option<bevy::math::DVec3>,_frost:&FrostSurface)->bool{false}
    /// Selected two-link proof receives actual owner paid rows: the already
    /// validated prior rows at detached reconstruction, the full actual rows
    /// on capture. Existing single-link witnesses never admit a generator.
    fn confirmed_saved_building_links(&self,b:&global_supply::Building,links:BuildLinks,
        _rows:&BTreeMap<global_supply::BuildingId,global_supply::Building>,frost:&FrostSurface)->bool{
        links.legacy().is_some_and(|link|self.confirmed_saved_building(b,link,frost))
    }
    /// Full sorted candidate geometry/link collision proof BEFORE inserting
    /// any saved row in the live scene. Fail closed without real geometry.
    fn confirmed_saved_topology(&self,buildings:&[global_supply::Building],_frost:&FrostSurface)->bool{buildings.is_empty()}
    /// Exact seeded gas catalogue for the selected actual world, not a
    /// fabricated hidden resource or a generic no-scene capability.
    fn confirmed_scanner_catalogue(&self,_forest:&ForestWorldIdentity)->bool{false}
    fn confirmed_robot_consumer(&self,_forest:&ForestWorldIdentity)->bool{false}
    /// Both selected and unselected actual native source must match. A new
    /// selected profile is never inferred from paths/asset ready alone; the
    /// default witness cannot admit it even with zero paid robot rows.
    fn confirmed_robot_support_profile(&self,_forest:&ForestWorldIdentity,expected:Option<&FrozenRobotTrackProfile>)->bool{expected.is_none()}
    /// Actual selected original imported generator and exact frozen terms,
    /// even before the first purchase. Default witness only supports absent.
    fn confirmed_generator_profile(&self,_forest:&ForestWorldIdentity,expected:Option<FrozenGasGeneratorTerms>)->bool{expected.is_none()}

    /// A paid Workshop/Hangar requires real exact original model geometry,
    /// current neutral mechanical support/occupancy and the SAME detached
    /// candidate frost. A tools-only witness cannot grant a paid stage.
    fn confirmed_saved_station(&self,stage:StationStage,_selection:&FrozenStationSelection,_frost:&FrostSurface)->bool{
        stage==StationStage::Base
    }
    /// Restore (including existing-slot writer validation) requires the
    /// exact detached original candidate geometry and its Frost. Do not
    /// compare the old paid stage with today's newer live station root.
    fn confirmed_detached_station_source(&self,stage:StationStage,_selection:&FrozenStationSelection,_frost:&FrostSurface)->bool{
        stage==StationStage::Base
    }
    /// Exact combined original Base/side-wing/access reservation against
    /// actual industry building, cable, pipe, gas and robot candidate rows.
    /// Both capture and restore require it, including an empty combined
    /// state: absence of individual rows is not proof of the selected plan.
    fn confirmed_combined_station_industry(&self,_read:&CombinedStationIndustryRead<'_>)->bool{false}
    /// Additional current live publication of those exact combined rows and
    /// support. Required at save and initial release, never fabricated from
    /// detached geometry or a historical station-only readiness flag.
    fn confirmed_live_combined_station_industry(&self,_read:&CombinedStationIndustryRead<'_>)->bool{false}
    /// Full original candidate robot/paid-building topology, including
    /// persisted assigned route waypoints. No trust in current rendered roots.
    fn confirmed_saved_robot_topology(&self,robots:&std::collections::BTreeMap<crate::global_automation::RobotId,crate::global_automation::Robot>,
        _buildings:&std::collections::BTreeMap<global_supply::BuildingId,global_supply::Building>,_frost:&FrostSurface)->bool{robots.is_empty()}
}

/// Read-only detached owner view used ONLY after decoding the same outer
/// typed receipt ledger, and against actual validated core frost/wallet.
/// It cannot perform any gameplay transaction or synthesize an area receipt.
struct RestoreOwner<'a,W> {
    world:WorldIdentity,forest:&'a ForestWorldIdentity,profile:&'a crate::global_save_adapter::GlobalSaveProfile,frontier:u64,mode:AuthorityMode,
    frost:&'a FrostSurface,economy:&'a ForestEconomy,ledger:&'a SharedExternalLedger,
    witness:&'a W,time:Option<WorldTimeSnapshot>,
}
impl<W:ExtendedSceneWitness> IndustryAuthority for RestoreOwner<'_,W> {
    fn frozen_world_profile(&self)->Option<&crate::global_save_adapter::GlobalSaveProfile>{Some(self.profile)}
    fn world_identity(&self)->WorldIdentity{self.world}
    fn forest_identity(&self)->&ForestWorldIdentity{self.forest}
    fn confirmed_frontier(&self)->u64{self.frontier}
    fn frost(&self)->&FrostSurface{self.frost}
    fn actor_ground(&self,_:u8)->Option<bevy::math::DVec3>{None}
    fn verified_field(&self,id:global_supply::GasFieldId,ground:bevy::math::DVec3)->bool{
        self.witness.confirmed_saved_field(id,ground,self.frost)
    }
    fn verified_build(&self,_:bevy::math::DVec3,_:global_supply::BuildKind,_:Option<bevy::math::DVec3>)->bool{false}
    fn verified_restored_build(&self,b:&global_supply::Building,link:Option<bevy::math::DVec3>)->bool{
        self.witness.confirmed_saved_building(b,link,self.frost)
    }
    fn verified_restored_build_links(&self,b:&global_supply::Building,links:BuildLinks,
        prior:&BTreeMap<global_supply::BuildingId,global_supply::Building>)->bool{
        self.witness.confirmed_saved_building_links(b,links,prior,self.frost)
    }
    fn verified_robot_ground(&self,id:Option<crate::global_automation::RobotId>,kind:crate::global_automation::RobotKind,ground:bevy::math::DVec3)->bool{
        id.is_some_and(|id|self.witness.confirmed_robot(id,kind,ground))
    }
    fn authorized_robot_purchase(&self,_:u8,_:crate::global_automation::RobotKind,_:bevy::math::DVec3)->bool{false}
    fn authorize_robot_control(&self,_:u8,_:crate::global_automation::RobotId)->bool{false}
    fn verified_job_route(&self,_:u8,_:crate::global_automation::RobotId,_:&[crate::thaw::FrostCell])->bool{false}
    fn debit_industry_once(&mut self,_:IndustryDebitQuote)->Result<(),String>{Err("detached restore cannot debit".into())}
    fn confirmed_industry_order(&self,order:PaidIndustryOrder)->bool{self.ledger.confirmed_industry_order(order)}
    fn confirmed_industry_order_count(&self)->usize{self.ledger.confirmed_industry_order_count()}
    fn service_requests(&self,_:u64,_:f64)->Result<Vec<global_supply::ServiceRequest>,String>{Err("detached restore cannot tick".into())}
    fn apply_service(&mut self,_:u64,_:global_supply::ConsumerId,_:global_supply::ServiceNeed)->Result<(),String>{Err("detached restore cannot deliver".into())}
    fn work_permits(&self,_:u64,_:f64,_:&std::collections::BTreeMap<crate::global_automation::RobotId,crate::global_automation::Robot>)
        ->Result<Vec<crate::global_automation::WorkPermit>,String>{Err("detached restore cannot tick".into())}
    fn traverse_robot(&self,_:crate::global_automation::RobotId,_:crate::global_automation::RobotKind,
        _:bevy::math::DVec3,_:bevy::math::DVec3,_:f64)->Option<bevy::math::DVec3>{None}
    fn apply_robot_work(&mut self,_:&crate::global_automation::WorkIntent)->Result<crate::thaw::ThawDelta,String>{
        Err("detached restore cannot apply heat".into())
    }
}
impl<W:ExtendedSceneWitness> ResearchAuthority for RestoreOwner<'_,W> {
    fn mode(&self)->AuthorityMode{self.mode}
    fn world_identity(&self)->WorldIdentity{self.world}
    fn forest_identity(&self)->&ForestWorldIdentity{self.forest}
    fn confirmed_frontier(&self)->u64{self.frontier}
    fn available_team_balance(&self)->f64{self.economy.balance()}
    fn authorize_rank_order(&self,_:global_research::OrderId,_:ResearchNode)->bool{false}
    fn debit_rank_once(&mut self,_:RankDebitQuote)->Result<DebitResult,String>{Err("detached restore cannot debit".into())}
    fn confirmed_rank_order(&self,order:PaidRank)->bool{self.ledger.confirmed_rank_order(order)}
    fn confirmed_rank_order_count(&self)->usize{self.ledger.confirmed_rank_order_count()}
}
impl<W:ExtendedSceneWitness> ProgressAuthority for RestoreOwner<'_,W> {
    fn frost_face_resolution(&self)->u32{self.frost.face_resolution()}
    fn mode(&self)->AuthorityMode{self.mode}
    fn world_identity(&self)->WorldIdentity{self.world}
    fn forest_identity(&self)->&ForestWorldIdentity{self.forest}
    fn frame_clock(&self)->global_progress_stats::FrameClock{
        global_progress_stats::FrameClock {tick:self.time.map_or(0,|t|t.confirmed_frame),elapsed_s:0.0}
    }
    fn confirmed_source_sequence(&self)->u64{self.frontier}
    fn paid_area_m2(&self)->f64{self.economy.area()}
    fn available_team_balance(&self)->f64{self.economy.balance()}
    fn confirmed_receipt(&self,_:u64,_:&crate::thaw::ThawDelta)->Option<global_progress_stats::ReceiptAttribution>{None}
}

fn validate_scanner_rank(research:Option<&GlobalResearch>,profiles:&ExtendedProfiles,
    forest:&ForestWorldIdentity,witness:&impl ExtendedSceneWitness)->Result<(),String>{
    let Some(state)=research else{return Ok(());};
    if state.rank(global_research::ResearchTrack::Geology)==0{return Ok(());}
    if !witness.confirmed_scanner_catalogue(forest){
        return Err("paid Geology rank requires exact actual scanner catalogue".into());
    }
    profiles.industry_environment.as_ref().ok_or("paid Geology requires actual gas/scanner profile")?
        .effective_scanner_range(state.effects().scanner_range,forest)?;
    Ok(())
}
fn validate_robot_rank(research:Option<&GlobalResearch>,profiles:&ExtendedProfiles,mode:AuthorityMode,
    forest:&ForestWorldIdentity,witness:&impl ExtendedSceneWitness)->Result<(),String>{
    if !witness.confirmed_robot_support_profile(forest,profiles.robot_track_profile()){
        return Err("actual selected original robot support profile/import differs".into());
    }
    if profiles.generator_terms().is_some()&&mode!=AuthorityMode::NormalSolo
        &&!(mode==AuthorityMode::NormalHost&&profiles.hd_combined_generator_network_selected())
        ||!witness.confirmed_generator_profile(forest,profiles.generator_terms()){
        return Err("actual selected original gas generator profile/import or authority differs".into());
    }
    let actual_robot_rank=research.is_some_and(|r|r.rank(global_research::ResearchTrack::Robotics)>0
        ||profiles.paged_robot_research_selected()&&r.rank(global_research::ResearchTrack::Engineering)>0);
    if actual_robot_rank
        &&(mode!=AuthorityMode::NormalSolo&&!profiles.paged_robot_research_selected()
            ||profiles.industry.is_none()||!witness.confirmed_robot_consumer(forest)){
        return Err("paid Robotics requires actual native Solo robot consumer".into());
    }
    Ok(())
}
/// Restore the actual typed external ledger, matching domain state and all
/// core validators, in one detached state. The outer Session installs only
/// this complete result. Exact expected world must be selected by the true
/// host/solo authority, not inferred from seed or current source counter.
pub fn restore_extended_checkpoint(
    bytes:&[u8],context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,
    expected_world:WorldIdentity,expectation:CheckpointExpectation,witness:&impl ExtendedSceneWitness,
)->Result<ExtendedLoaded,String> {
    let cp=parse_extended(bytes)?;
    restore_extended_payload(&cp,context,profiles,expected_world,expectation,witness)
}
fn restore_extended_payload(
    cp:&ExtendedCheckpoint,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,
    expected_world:WorldIdentity,expectation:CheckpointExpectation,witness:&impl ExtendedSceneWitness,
)->Result<ExtendedLoaded,String> {
    let sections=cp.sections();
    let frontier=cp.core.source_sequence();
    let mode=validate_extended_sections_binding(context,profiles,sections,expected_world,expectation,
        frontier,cp.core.network().map(|n|n.world))?;
    let prepared=global_save_adapter::prepare_global_restore_for_extended(
        context.profile,cp.core.forest(),context.asset_root,profiles.configured_heat,
    )?;
    let actual_profile=extended_network_profile(context,&prepared.economy,profiles)?;
    if expected_world.profile!=actual_profile||cp.core.authority_profile()!=actual_profile{
        return Err("extended immutable profile mismatch".into());
    }
    let domains=restore_extended_domains(context,profiles,sections,expected_world,actual_profile,frontier,mode,&prepared,witness)?;
    let mut loaded=restore_prepared_wallet(context,cp.core.forest(),&domains.proof,prepared)?;
    let restored=finish_extended_domains(context,sections,expected_world,frontier,mode,&loaded.frost,&mut loaded.economy,
        domains,witness)?;
    let core=global_checkpoint::restore_checkpoint_structure(context,&cp.core,expectation,loaded,actual_profile)?;
    let RestoredExtendedSections{ledger,industry,research,garage,stats,time,jetpack}=restored;
    Ok(ExtendedLoaded {core,ledger,industry,research,garage,stats,time,jetpack})
}

/// Before allocating detached domains, bind exactly the selected outer role,
/// source and typed capability sections to the known actual core metadata.
fn validate_extended_sections_binding(
    context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,cp:ExtendedSectionsRead<'_>,
    expected_world:WorldIdentity,expectation:CheckpointExpectation,frontier:u64,network_world:Option<WorldIdentity>,
)->Result<AuthorityMode,String>{
    if context.sandbox||!sections_match(profiles,cp.industry.is_some(),cp.research.is_some(),
        cp.garage.is_some(),cp.stats.is_some(),cp.time.is_some())
        ||profiles.storage_power!=cp.storage_power.is_some()||profiles.station.is_some()!=cp.station.is_some()
        ||profiles.jetpack.is_some()!=cp.jetpack.is_some()
        ||!profiles.hd_combined_network_selected()&&(profiles.storage_power||profiles.normal_scene.is_some()||profiles.jetpack.is_some())&&!matches!(expectation.authority,AuthorityExpectation::Solo)
        ||(profiles.network_industry_topology_v15||profiles.network_hd_scene.is_some())&&!matches!(expectation.authority,AuthorityExpectation::Host(_))
        || cp.ledger.world!=expected_world||frontier<expectation.minimum_source_sequence
        || network_world.is_some_and(|w|w!=expected_world)
    {
        return Err("foreign or mismatching extended checkpoint capabilities".into());
    }
    let mode=match (expectation.authority,network_world) {
        (AuthorityExpectation::Solo,None)=>AuthorityMode::NormalSolo,
        (AuthorityExpectation::Host(expected),Some(_)) if expected.is_none_or(|w|w==expected_world)=>AuthorityMode::NormalHost,
        _=>return Err("extended checkpoint authority mismatch".into()),
    };
    Ok(mode)
}
struct ValidatedExtendedDomains {
    ledger:SharedExternalLedger,industry:Option<IndustryState>,research:Option<GlobalResearch>,
    garage:Option<ValidatedGarageLedger>,time:Option<crate::global_world_time::GlobalWorldTime>,
    raw_time:Option<WorldTimeSnapshot>,proof:ValidatedExternalSpend,jetpack:Option<JetpackReserveRecord>,
}
/// All original typed ledger/station/industry/research/garage checks run on
/// the actual detached Frost and empty frozen catalogue before any wallet
/// is restored. The private proof is the only external spending authority.
fn restore_extended_domains(
    context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,cp:ExtendedSectionsRead<'_>,
    expected_world:WorldIdentity,actual_profile:u64,frontier:u64,mode:AuthorityMode,
    prepared:&global_save_adapter::PreparedGlobalRestore,witness:&impl ExtendedSceneWitness,
)->Result<ValidatedExtendedDomains,String>{
    let ledger=SharedExternalLedger::restore_snapshot(
        cp.ledger,expected_world,context.profile.identity(),frontier,profiles,
    )?;
    let raw_time=cp.time;
    let time=raw_time.map(|t|crate::global_world_time::GlobalWorldTime::restore(actual_profile,t))
        .transpose().map_err(str::to_string)?;
    if ledger.charge.iter().any(|c|c.last_confirmed_frame.is_some_and(|f|
        raw_time.is_none_or(|t|f>t.confirmed_frame))) {
        return Err("extended charge receipt after confirmed frame".into());
    }
    // No debits here: validate the exact typed domain rows against the
    // canonical detached ledger and actual scene/frost before accepting it.
    let old_owner=RestoreOwner {world:expected_world,forest:context.profile.identity(),profile:context.profile,frontier,mode,
        frost:&prepared.frost,economy:&prepared.economy,ledger:&ledger,witness,time:raw_time};
    let mut industry=cp.industry.zip(profiles.industry.as_ref())
        .map(|(b,p)|IndustryState::restore_chunk(b,p,&old_owner)).transpose()?;
    if let Some(storage)=cp.storage_power.cloned(){
        industry.as_mut().ok_or("schema-4 storage needs actual detached industry")?.restore_storage_power(storage)?;
    }
    if let Some(state)=industry.as_ref() {
        // Individual rows were verified against the actual detached frost by
        // RestoreOwner above. The full set must also fit together before any
        // live renderer/placement/authority installs those candidate rows.
        state.validate_checkpoint_topology(|rows|witness.confirmed_saved_topology(rows,&prepared.frost))?;
        if mode!=AuthorityMode::NormalSolo&&!state.robots().robots().is_empty()
            &&!(mode==AuthorityMode::NormalHost&&profiles.hd_combined_network_selected()&&profiles.robot_track_profile().is_some()
                &&witness.confirmed_robot_support_profile(context.profile.identity(),profiles.robot_track_profile())){
            return Err("robot ownership requires actual local Solo or selected combined HD original Host".into());
        }
        if !witness.confirmed_saved_robot_topology(state.robots().robots(),state.supply().buildings(),&prepared.frost){
            return Err("actual detached robot topology/route witness unavailable".into());
        }
        if raw_time.is_none_or(|t|state.last_tick().unwrap_or(0)!=t.confirmed_frame) {
            return Err("restored industry tick/time frontier mismatch".into());
        }
    }
    let research=cp.research.zip(profiles.research.as_ref())
        .map(|(b,p)|GlobalResearch::restore_chunk(b,p,&old_owner)).transpose()?;
    // Derive the effective machine capacity from the validated paid rank;
    // no untrusted multiplier in the snapshot and no purchase/charge replay.
    let machine=paid_fleet_factors_for_profiles(profiles,research.as_ref())?;
    if profiles.paged_robot_research_selected(){
        industry.as_ref().ok_or("selected restored robot industry missing")?
            .validate_robot_efficiency(research.as_ref().map_or(1.,|r|r.effects().machine_drive_efficiency))?;
    }
    validate_machine_mode(mode,profiles,machine)?;
    validate_scanner_rank(research.as_ref(),profiles,context.profile.identity(),witness)?;
    validate_robot_rank(research.as_ref(),profiles,mode,context.profile.identity(),witness)?;
    let garage=cp.garage.zip(profiles.fleet.as_ref()).map(|(g,f)|g.restore(f,machine)).transpose()?;
    let (proof,station,jetpack)=ledger.prove(industry.as_ref(),research.as_ref(),garage.as_ref().zip(profiles.fleet.as_ref()),machine,
        profiles.station.as_ref(),profiles.jetpack.as_ref(),cp.jetpack.and_then(|s|s.local),&prepared.economy,&prepared.owned,
        frontier,raw_time.map(|t|t.confirmed_frame))?;
    if station!=cp.station{return Err("saved station stage differs from exact canonical paid orders".into());}
    if jetpack!=cp.jetpack{return Err("saved Jetpack reserve/terms differ from actual selected paid order".into());}
    if let Some((stage,selection))=station.zip(profiles.station.as_ref()){
        if !witness.confirmed_detached_station_source(stage.stage,selection,&prepared.frost){
            return Err("detached original paid station geometry/source witness unavailable".into());
        }
        if let Some(industry)=industry.as_ref(){
            let read=CombinedStationIndustryRead::new(expected_world,frontier,raw_time.ok_or("actual combined world time missing")?.confirmed_frame,
                stage.stage,selection,industry,&prepared.frost);
            if !witness.confirmed_combined_station_industry(&read){
                return Err("detached combined original station/industry topology proof unavailable".into());
            }
        }
    }
    // Drop the detached pre-wallet view before restoring the complete spend.
    drop(old_owner);
    Ok(ValidatedExtendedDomains{ledger,industry,research,garage,time,raw_time,proof,jetpack:jetpack.and_then(|s|s.local)})
}
struct RestoredExtendedSections {
    ledger:SharedExternalLedger,industry:Option<IndustryState>,research:Option<GlobalResearch>,
    garage:Option<ValidatedGarageLedger>,stats:Option<GlobalProgressStats>,
    time:Option<crate::global_world_time::GlobalWorldTime>,jetpack:Option<JetpackReserveRecord>,
}
/// After restoring the actual detached wallet exactly once, apply only the
/// genuinely purchased research factors and validate the actual stats.
fn finish_extended_domains(
    context:&CheckpointContext<'_>,cp:ExtendedSectionsRead<'_>,expected_world:WorldIdentity,
    frontier:u64,mode:AuthorityMode,frost:&FrostSurface,economy:&mut ForestEconomy,
    domains:ValidatedExtendedDomains,witness:&impl ExtendedSceneWitness,
)->Result<RestoredExtendedSections,String>{
    let ValidatedExtendedDomains{ledger,industry,research,garage,time,raw_time,proof:_,jetpack}=domains;
    // Only the detached actual wallet reconstructed above, AFTER all paid
    // research rows close. Never replay a purchase, alter the catalog or
    // publish a runtime with a paid heat rank's effect silently missing.
    let factors=paid_research_heat_factors(research.as_ref())?;
    economy.install_research_heat_factors(factors)?;
    let stats_owner=RestoreOwner {world:expected_world,forest:context.profile.identity(),profile:context.profile,frontier,mode,
        frost,economy,ledger:&ledger,witness,time:raw_time};
    let stats=cp.stats.map(|b|GlobalProgressStats::restore_chunk(b,&stats_owner)).transpose()?;
    drop(stats_owner);
    Ok(RestoredExtendedSections{ledger,industry,research,garage,stats,time,jetpack})
}

/// Load only the bounded explicit same slot type and exact actual world.
/// Opening a V1/V2 slot through this route fails without migration.
pub fn load_extended_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,
    expected_world:WorldIdentity,expectation:CheckpointExpectation,witness:&impl ExtendedSceneWitness,
)->Result<ExtendedLoaded,String> {
    let bytes=global_checkpoint::read_checkpoint_bytes(path,MAX_EXTENDED_BYTES)?;
    restore_extended_checkpoint(&bytes,context,profiles,expected_world,expectation,witness)
}

/// Cold startup of an explicitly selected new-format slot. Adopt only its
/// actual stored candidate epoch after full detached validation against the
/// caller's real scene, frozen profile, authority role and source bound. No
/// sidecar, inferred seed epoch, or legacy migration. Known-world callers
/// must use the exact-world loader instead.
pub(crate) fn load_selected_extended_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,
    expectation:CheckpointExpectation,witness:&impl ExtendedSceneWitness,
)->Result<(WorldIdentity,ExtendedLoaded),String> {
    if matches!(expectation.authority,AuthorityExpectation::Host(Some(_))){
        return Err("known world requires exact extended checkpoint loader".into());
    }
    let bytes=global_checkpoint::read_checkpoint_bytes(path,MAX_EXTENDED_BYTES)?;
    let cp=parse_extended(&bytes)?;
    let world=cp.ledger.world;
    let loaded=restore_extended_payload(&cp,context,profiles,world,expectation,witness)?;
    Ok((world,loaded))
}

/// Warm resume: never accept a newer-looking core that silently loses any
/// proven domain purchases/discoveries/actor progress/confirmed time.
pub fn load_extended_checkpoint_successor(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,expected_world:WorldIdentity,
    expectation:CheckpointExpectation,prior:&ExtendedCheckpoint,witness:&impl ExtendedSceneWitness,
)->Result<ExtendedLoaded,String> {
    let prior_expectation=CheckpointExpectation{minimum_source_sequence:0,..expectation};
    drop(restore_extended_payload(prior,context,profiles,expected_world,prior_expectation,witness)?);
    let bytes=global_checkpoint::read_checkpoint_bytes(path,MAX_EXTENDED_BYTES)?;
    let next=parse_extended(&bytes)?;
    let next_expectation=CheckpointExpectation{
        minimum_source_sequence:expectation.minimum_source_sequence.max(prior.core.source_sequence()),..expectation};
    let loaded=restore_extended_payload(&next,context,profiles,expected_world,next_expectation,witness)?;
    validate_extended_successor(prior,&next)?;
    Ok(loaded)
}

/// Atomic normal-mode extended save. The same validated native slot
/// primitive as V1/V2 performs synced sibling temp, exact previous-byte
/// recheck/replacement and no-clobber publication for missing destinations.
/// The old codec cannot silently strip V3 sections; this writer likewise
/// rejects old schemas rather than converting or superseding them.
pub fn write_extended_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,
    checkpoint:&ExtendedCheckpoint,witness:&impl ExtendedSceneWitness,
)->Result<(),String> {
    write_extended_inner(path,context,profiles,checkpoint,witness,true)
}
/// First publication must fail if any destination already exists. The
/// hard-link no-clobber gate is also retained across the race after capture.
pub fn write_extended_checkpoint_new(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,
    checkpoint:&ExtendedCheckpoint,witness:&impl ExtendedSceneWitness,
)->Result<(),String> {
    write_extended_inner(path,context,profiles,checkpoint,witness,false)
}
fn write_extended_inner(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,
    checkpoint:&ExtendedCheckpoint,witness:&impl ExtendedSceneWitness,allow_existing:bool,
)->Result<(),String> {
    let world=checkpoint.ledger.world;
    let expectation=match checkpoint.core.network() {
        Some(_)=>CheckpointExpectation::host(Some(world),0),
        None=>CheckpointExpectation::solo(),
    };
    drop(restore_extended_payload(checkpoint,context,profiles,world,expectation,witness)?);
    let bytes=encode_extended_checkpoint(checkpoint)?;
    global_checkpoint::publish_validated_checkpoint_bytes(path,&bytes,MAX_EXTENDED_BYTES,allow_existing,|old_bytes| {
        let old=parse_extended(old_bytes)?;
        drop(restore_extended_payload(&old,context,profiles,world,expectation,witness)?);
        validate_extended_successor(&old,checkpoint)
    })
}

/// The selected actual slot identity is not evidence that an untrusted file
/// is valid. Cold resume must independently select/validate its profile and
/// exact world and still run the complete restore above; this accessor is
/// only for a trusted already-captured in-process checkpoint.
impl ExtendedCheckpoint {
    pub fn world(&self)->WorldIdentity {self.ledger.world}
    pub fn source_sequence(&self)->u64 {self.core.source_sequence()}
}

/// Previously admitted IDs (even denied/unpaid) are closed for good. A
/// coherent fresh ledger may still not retroactively change their outcome.
fn paid_suffix_after_admission(old:[Option<u32>;2],suffix:&[PaidOrder])->bool {
    suffix.iter().all(|r|old.get(usize::from(r.order.player)).is_some_and(|old|r.order.seq>old.unwrap_or(0)))
}
#[cfg(test)]
mod admission_successor_regressions {
    use super::*;
    #[test]
    fn previously_denied_ids_cannot_become_paid_in_checkpoint_successor() {
        let row=|seq|PaidOrder{order:SharedOrderId{player:0,seq},item:ExternalItem::Vehicle(0),euros:1.0};
        assert!(!paid_suffix_after_admission([Some(10),None],&[row(8)]));
        assert!(!paid_suffix_after_admission([Some(10),None],&[row(10)]));
        assert!(paid_suffix_after_admission([Some(10),None],&[row(11)]));
    }
}

/// Before atomic replacement of an existing explicitly extended slot,
/// validate BOTH snapshots through restore_extended_checkpoint with their
/// trusted expectations and then this monotone successor relation.
pub fn validate_extended_successor(old:&ExtendedCheckpoint,new:&ExtendedCheckpoint)->Result<(),String> {
    global_checkpoint::validate_extended_core_successor(&old.core,&new.core)?;
    validate_extended_sections_successor(old.sections(),new.sections())
}
fn validate_extended_sections_successor(old:ExtendedSectionsRead<'_>,new:ExtendedSectionsRead<'_>)->Result<(),String>{
    if old.ledger.world!=new.ledger.world||old.ledger.forest!=new.ledger.forest
        || old.ledger.source_frontier>new.ledger.source_frontier
        || old.ledger.admitted.iter().zip(new.ledger.admitted).any(|(a,b)|*a>b)
        || old.industry.is_some()!=new.industry.is_some()
        || old.research.is_some()!=new.research.is_some()
        || old.garage.is_some()!=new.garage.is_some()
        || old.stats.is_some()!=new.stats.is_some()
        || old.time.is_some()!=new.time.is_some()
        ||old.storage_power.is_some()!=new.storage_power.is_some()
        ||old.station.is_some()!=new.station.is_some()
        ||old.jetpack.is_some()!=new.jetpack.is_some()
        || old.ledger.orders.len()>new.ledger.orders.len()
        || !old.ledger.orders.iter().zip(&new.ledger.orders).all(|(a,b)|a.same(*b))
        || !paid_suffix_after_admission(old.ledger.admitted,&new.ledger.orders[old.ledger.orders.len()..])
        || old.ledger.garage_charge_total>new.ledger.garage_charge_total
    {return Err("extended checkpoint loses/reorders accepted purchases or capability".into());}
    if let (Some(a),Some(b))=(old.station,new.station){
        if a.version!=b.version||a.stage>b.stage||a.last_paid_frame>b.last_paid_frame||a.last_paid_source>b.last_paid_source
            ||a.stage==b.stage&&a!=b{return Err("station stage or prior paid frontier rollback".into());}
        let closed=old.time.ok_or("old station checkpoint misses actual world time")?.confirmed_frame;
        let prior_source=old.ledger.source_frontier;
        // Cannot insert a stage purchase in a previously closed frame or
        // earlier source history, including previously denied serials.
        for row in &new.ledger.orders[old.ledger.orders.len()..]{
            if let ExternalItem::Station{source,frame,..}=row.item{
                if frame<=closed||source<prior_source{return Err("retroactive station purchase in closed prior checkpoint".into());}
            }
        }
    }
    if let (Some(a),Some(b))=(old.jetpack,new.jetpack){
        if a.version!=b.version||a.terms!=b.terms{return Err("selected Jetpack immutable terms rollback".into());}
        let old_time=old.time.ok_or("old selected Jetpack missing confirmed time")?;
        let new_time=new.time.ok_or("new selected Jetpack missing confirmed time")?;
        old_time.validate_successor(new_time).map_err(str::to_string)?;
        let frames=new_time.confirmed_frame-old_time.confirmed_frame;
        let ticks=(new_time.phase_tick-old_time.phase_tick) as f64
            +(f64::from_bits(new_time.carry_bits)-f64::from_bits(old_time.carry_bits));
        let elapsed=ticks/f64::from(crate::global_world_time::WORLD_TICK_HZ);
        let capacity=f64::from_bits(a.terms[1]);let regen=f64::from_bits(a.terms[2]);
        if !elapsed.is_finite()||elapsed<0.||!capacity.is_finite()||capacity<=0.||!regen.is_finite()||regen<=0.{
            return Err("invalid selected Jetpack successor time/terms".into());
        }
        match (a.local,b.local){
            (Some(_),None)=>return Err("lost actual paid Jetpack reserve".into()),
            (Some(x),Some(y))=>{
                let before=f64::from_bits(x.reserve_bits);let after=f64::from_bits(y.reserve_bits);
                let tolerance=1e-8_f64.max(capacity*128.*f64::EPSILON);
                if !before.is_finite()||!after.is_finite()||before<0.||after<0.||before>capacity||after>capacity
                    ||y.ignition_sequence<x.ignition_sequence||y.ignition_sequence-x.ignition_sequence>frames.saturating_mul(4096)
                    ||elapsed==0.&&x!=y||after-before>elapsed*regen+tolerance||before-after>elapsed+tolerance{
                    return Err("Jetpack successor invents reserve, burn or ignition outside actual confirmed time".into());
                }
            }
            (None,Some(_))=>{
                // A new bought record cannot appear in a previously closed
                // actual source/frame, even if a stale order ID is replayed.
                let paid=new.ledger.orders[old.ledger.orders.len()..].iter().find_map(|r|match r.item{
                    ExternalItem::Jetpack{source,frame,..}=>Some((source,frame)),_=>None});
                if paid.is_none_or(|(source,frame)|source<old.ledger.source_frontier||frame<=old_time.confirmed_frame){
                    return Err("retroactive Jetpack purchase in closed checkpoint".into());
                }
            }
            (None,None)=>{},
        }
    }
    validate_charge_frames(&old.ledger.charge)?;
    validate_charge_frames(&new.ledger.charge)?;
    let old_latest=old.ledger.charge.iter().filter_map(|c|c.last_confirmed_frame).max().unwrap_or(0)
        .max(old.time.map_or(0,|t|t.confirmed_frame));
    let mut increments=Vec::new();
    for (a,b) in old.ledger.charge.iter().zip(new.ledger.charge.iter()) {
        if a.last_confirmed_frame>b.last_confirmed_frame||a.delivered_kwh>b.delivered_kwh
            ||a.euros>b.euros||a.count>b.count
        {return Err("extended vehicle charge frontier rollback".into());}
        if a.count==b.count {
            if a.last_confirmed_frame!=b.last_confirmed_frame
                ||a.delivered_kwh.to_bits()!=b.delivered_kwh.to_bits()||a.euros.to_bits()!=b.euros.to_bits()
            {return Err("rewritten prior vehicle charge".into());}
        } else {
            let end=b.last_confirmed_frame.ok_or("vehicle charge misses confirmed frame")?;
            if end<=old_latest||b.euros<=a.euros||b.delivered_kwh<=a.delivered_kwh
            {return Err("new charge not after old global confirmed frontier".into());}
            increments.push((end,b.count-a.count));
        }
    }
    let paid_count=increments.iter().try_fold(0u64,|sum,(_,n)|sum.checked_add(*n).ok_or("vehicle charge successor count overflow"))?;
    if let (Some(a),Some(b))=(&old.storage_power,&new.storage_power){
        a.validate_successor(b,old_latest)?;
        for (x,y) in a.vehicles().iter().zip(b.vehicles()){
            if y.count>x.count{increments.push((y.last_frame,y.count-x.count));}
        }
    }
    increments.sort_unstable();
    let mut count=0u64;let mut previous=0;
    for (end,n) in increments{
        count=count.checked_add(n).ok_or("vehicle charge successor count overflow")?;
        if end<=old_latest||previous==end||count>end-old_latest{return Err("impossible new global energy frame chronology".into());}
        previous=end;
    }
    if (paid_count==0 && old.ledger.garage_charge_total.to_bits()!=new.ledger.garage_charge_total.to_bits())
        || (paid_count>0 && old.ledger.garage_charge_total>=new.ledger.garage_charge_total)
    {return Err("vehicle charge total not a monotone append".into());}
    if let (Some(a),Some(b))=(&old.garage,&new.garage){
        for i in 0..5{
            if a.owned[i]&&!b.owned[i]{return Err("vehicle ownership rollback".into());}
            if !a.owned[i]{continue;} // new purchase validated by full ledger above
            let before=old.ledger.charge[i];let after=new.ledger.charge[i];
            let x=old.storage_power.as_ref().map(|s|s.vehicles()[i]).unwrap_or_default();
            let y=new.storage_power.as_ref().map(|s|s.vehicles()[i]).unwrap_or_default();
            let delivered=(after.delivered_kwh-before.delivered_kwh)+(y.installed-x.installed);
            let increase=b.battery[i]-a.battery[i];
            let n=(after.count-before.count).checked_add(y.count-x.count).ok_or("battery energy successor count overflow")?;
            let supplied_round=if new.storage_power.is_some(){accumulated_rounding(y.installed,x.installed,y.count)}else{0.};
            if n==0{
                if increase>0.0{return Err("vehicle battery increases without new charge".into());}
            }else if increase-delivered>accumulated_rounding(after.delivered_kwh,before.delivered_kwh,after.count)
                +supplied_round+accumulated_rounding(a.battery[i],b.battery[i],n){
                return Err("vehicle battery increases beyond newly confirmed charge".into());
            }
        }
    }
    if let (Some(a),Some(b))=(&old.industry,&new.industry) {
        IndustryState::validate_checkpoint_successor(a,b)?;
    }
    if let (Some(a),Some(b))=(&old.research,&new.research) {
        GlobalResearch::validate_checkpoint_successor(a,b)?;
    }
    if let (Some(a),Some(b))=(&old.stats,&new.stats) {
        GlobalProgressStats::validate_checkpoint_successor(a,b)?;
    }
    if let (Some(a),Some(b))=(&old.time,&new.time) {
        a.validate_successor(*b).map_err(str::to_string)?;
    }
    Ok(())
}
