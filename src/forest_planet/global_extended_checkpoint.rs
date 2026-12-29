//! E249 opt-in extended authority checkpoint and single external-spend
//! ledger. Real checked research/industry/garage tokens, one existing wallet,
//! no free-form spending restore or silent V1/V2 migration.
use crate::{
    fleet::{Garage, GarageSpend, GarageSpendKind},
    fleet_profiles::{FleetProfiles, ValidatedGarageLedger},
    global_checkpoint::{self, AuthorityExpectation, CheckpointContext, CheckpointExpectation,
        GlobalCheckpoint, LoadedGlobalCheckpoint, MAX_FILE_BYTES},
    global_industry_state::{IndustryAuthority, IndustryDebitQuote, IndustryItem, IndustrySettings,
        IndustryState, MAX_INDUSTRY_BYTES, PaidIndustryOrder},
    global_object_frost::GlobalObjectMarks,
    global_progress_stats::{self, GlobalProgressStats, MAX_STATS_BYTES, ProgressAuthority},
    global_research::{self, AuthorityMode, DebitResult, FrozenResearchProfile, GlobalResearch,
        MAX_RESEARCH_BYTES, PaidRank, RankDebitQuote, ResearchAuthority, ResearchNode},
    global_save_adapter::{self, LoadedGlobal},
    global_story_adapter::GlobalStoryAdapter,
    global_supply::{self, bounded_rows},
    global_world_time::WorldTimeSnapshot,
    preview_economy::ForestEconomy,
    replica::{ReplicaSnapshot, WorldIdentity},
    save::{ForestSave, ForestWorldIdentity},
    thaw::{FINE_FACE_RESOLUTION, FrostSurface},
};
use serde::{Deserialize, Deserializer, Serialize};
use std::{collections::BTreeSet,path::Path};

const LEDGER_SCHEMA:u16=1;
const MAX_ORDERS:usize=512+64+15+5;
const MAX_LEDGER_BYTES:usize=512*1024;
const MAX_GARAGE_BYTES:usize=4096;
const MAX_TIME_BYTES:usize=1024;
pub const EXTENDED_SCHEMA:u16=3;
const FRAME_HEADER:usize=26;
const SECTION_COUNT:usize=7;
const SECTION_HEADER:usize=SECTION_COUNT*8;
const MAX_EXTENDED_BYTES:usize=FRAME_HEADER+SECTION_HEADER+MAX_FILE_BYTES
    +MAX_LEDGER_BYTES+MAX_INDUSTRY_BYTES+MAX_RESEARCH_BYTES+MAX_GARAGE_BYTES
    +MAX_STATS_BYTES+MAX_TIME_BYTES;

#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd,Serialize,Deserialize)]
pub struct SharedOrderId {pub player:u8,pub seq:u32}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Serialize,Deserialize)]
enum ExternalItem {
    Industry(IndustryItem),
    Research(ResearchNode),
    Vehicle(u8),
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
        }
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd)]
enum ItemKey {Building(u32),Robot(u32),Research(ResearchNode),Vehicle(u8)}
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
pub enum GarageDebitKey {
    Purchase(SharedOrderId),
    Charge {confirmed_frame:u64},
}
#[derive(Serialize,Deserialize)]
struct LedgerSnapshot {
    schema:u16,
    world:WorldIdentity,
    forest:ForestWorldIdentity,
    source_frontier:u64,
    #[serde(deserialize_with="bounded_orders")]
    orders:Vec<PaidOrder>,
    charge:[ChargeFrontier;5],
    // Chronological addition in exactly the same order as Garage::charge.
    garage_charge_total:f64,
}
fn bounded_orders<'de,D:Deserializer<'de>>(d:D)->Result<Vec<PaidOrder>,D::Error> {
    bounded_rows::<D,PaidOrder,MAX_ORDERS>(d)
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
fn debit_actual(e:&mut ForestEconomy,cost:f64)->Result<(),String> {
    let before=e.persistence_terms().2;
    let after=before+cost;
    if !cost.is_finite()||cost<=0.0||!after.is_finite()||after<=before {
        return Err("external debit cannot advance actual wallet spend".into());
    }
    e.pay_vehicle(cost)
}
fn tool_indices(e:&ForestEconomy)->Vec<usize> {
    let mut owned:Vec<_>=(0..e.tools().len()).filter(|&i|e.is_owned(i)).collect();
    owned.sort_by(|&a,&b|e.tools()[a].id.cmp(&e.tools()[b].id));
    owned
}

/// Additive paid history only. It never derives wallet balance, pays income
/// or owns a second wallet. The active Session passes its one actual
/// ForestEconomy into the non-replayable debit methods.
pub struct SharedExternalLedger {
    world:WorldIdentity,
    forest:ForestWorldIdentity,
    orders:Vec<PaidOrder>,
    frontier:[Option<u32>;2],
    bindings:FrozenBindings,
    charge:[ChargeFrontier;5],
    garage_charge_total:f64,
}
impl SharedExternalLedger {
    pub fn fresh(world:WorldIdentity,forest:&ForestWorldIdentity,economy:&ForestEconomy,profiles:&ExtendedProfiles)->Result<Self,String> {
        let tools=economy.persisted_tool_subtotal(&tool_indices(economy),economy.selected_index())?;
        if economy.sandbox() || !near_money(economy.persistence_terms().2,tools) {
            return Err("fresh external ledger requires actual tool-only normal wallet".into());
        }
        Self::empty(world,forest,profiles)
    }
    fn empty(world:WorldIdentity,forest:&ForestWorldIdentity,profiles:&ExtendedProfiles)->Result<Self,String> {
        forest.validate()?;
        if world.epoch==0||world.profile==0 {return Err("invalid external ledger world".into());}
        Ok(Self {
            world,forest:forest.clone(),orders:Vec::new(),frontier:[None;2],
            bindings:FrozenBindings::new(profiles)?,charge:[ChargeFrontier::default();5],garage_charge_total:0.0,
        })
    }
    fn check(&self,world:WorldIdentity,e:&ForestEconomy)->Result<(),String> {
        if self.world!=world||e.sandbox()||!e.balance().is_finite() {
            return Err("foreign or sandbox external debit authority".into());
        }
        Ok(())
    }
    fn check_record(&self,record:PaidOrder)->Result<(),String> {
        let i=usize::from(record.order.player);
        if i>=self.frontier.len()||record.order.seq==0||self.frontier[i].is_some_and(|s|record.order.seq<=s)
            || self.orders.len()>=MAX_ORDERS||!record.euros.is_finite()||record.euros<=0.0
            || self.orders.iter().any(|r|r.order==record.order||r.item_key()==record.item_key())
            || !(self.orders.iter().map(|r|r.euros).sum::<f64>()+record.euros).is_finite()
        {
            return Err("duplicate, stale or invalid external paid order".into());
        }
        Ok(())
    }
    fn insert_record(&mut self,record:PaidOrder) {
        self.frontier[usize::from(record.order.player)]=Some(record.order.seq);
        self.orders.push(record);
    }
    fn commit(&mut self,world:WorldIdentity,e:&mut ForestEconomy,record:PaidOrder)->Result<(),String> {
        self.check(world,e)?;
        self.check_record(record)?;
        // Exactly the existing wallet spend operation. All fallible local
        // checks are complete; the bookkeeping insert after debit cannot fail.
        debit_actual(e,record.euros)?;
        self.insert_record(record);
        Ok(())
    }
    pub fn debit_industry(
        &mut self,e:&mut ForestEconomy,quote:IndustryDebitQuote,
    )->Result<(),String> {
        let (world,frozen,order)=quote.consume();
        if self.bindings.industry.as_ref()!=Some(&frozen) {
            return Err("industry checkout from wrong frozen profile".into());
        }
        self.commit(world,e,PaidOrder::industry(order))
    }
    pub fn debit_research(
        &mut self,e:&mut ForestEconomy,quote:RankDebitQuote,
    )->Result<DebitResult,String> {
        let (world,frozen,order)=quote.consume();
        if self.bindings.research.as_ref()!=Some(&frozen) {
            return Err("research checkout from wrong frozen profile".into());
        }
        let record=PaidOrder::research(order);
        self.check(world,e)?;
        self.check_record(record)?;
        // pay_vehicle is fail-before-mutation. A declined debit is explicit
        // and never creates a paid row, unlike an uncertain remote payment.
        if debit_actual(e,record.euros).is_err(){return Ok(DebitResult::Rejected);}
        self.insert_record(record);
        Ok(DebitResult::Committed(order))
    }
    pub fn confirmed_industry_order(&self,order:PaidIndustryOrder)->bool {
        self.orders.iter().any(|r|r.same(PaidOrder::industry(order)))
    }
    pub fn confirmed_industry_order_count(&self)->usize {
        self.orders.iter().filter(|r|matches!(r.item,ExternalItem::Industry(_))).count()
    }
    pub fn confirmed_rank_order(&self,order:PaidRank)->bool {
        self.orders.iter().any(|r|r.same(PaidOrder::research(order)))
    }
    pub fn confirmed_rank_order_count(&self)->usize {
        self.orders.iter().filter(|r|matches!(r.item,ExternalItem::Research(_))).count()
    }

    /// The actual fleet checkout invokes this from Garage::buy_via/charge_via
    /// after a real station/owner check. Consume its non-wire checked token
    /// and verify the authoritative pre-debit Garage against all prior paid
    /// receipts. On success Fleet updates Garage exactly once as already
    /// defined; no second payment or synthetic fleet purchase is needed.
    pub(crate) fn debit_garage(
        &mut self,world:WorldIdentity,e:&mut ForestEconomy,profiles:&FleetProfiles,
        before:&Garage,offer:GarageSpend,key:GarageDebitKey,
    )->Result<(),String> {
        self.check(world,e)?;
        if profiles.face_resolution!=FINE_FACE_RESOLUTION
            || self.bindings.fleet.as_ref()!=Some(&postcard::to_stdvec(profiles).map_err(|e|e.to_string())?)
        {
            return Err("extended garage requires the exact frozen fine fleet profile".into());
        }
        offer.validate(profiles,before,e.balance())?;
        let proof=profiles.validate_normal_garage_ledger(
            profiles.version,profiles.face_resolution,before.owned,before.battery,before.paid,before.charge_cost,
        )?;
        self.reconcile_garage(Some((&proof,profiles)))?;
        let i=offer.tier();
        let cost=offer.cost();
        match (offer.kind(),key) {
            (GarageSpendKind::Purchase,GarageDebitKey::Purchase(order))=>{
                self.commit(world,e,PaidOrder {order,item:ExternalItem::Vehicle(i as u8),euros:cost})
            }
            (GarageSpendKind::Charge{delivered_kwh,..},GarageDebitKey::Charge{confirmed_frame})=>{
                let old=self.charge[i];
                if confirmed_frame==0||self.charge.iter().any(|c|c.last_confirmed_frame.is_some_and(|f|confirmed_frame<=f)) {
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

    fn reconcile_garage(&self,garage:Option<(&ValidatedGarageLedger,&FleetProfiles)>)->Result<(),String> {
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
            if let Some((_,profiles))=garage {
                if !accumulated_match(c.delivered_kwh*profiles.tiers[i].price_per_kwh,c.euros,c.count) {
                    return Err("invalid frozen charge tariff".into());
                }
            }
        }
        match garage {
            Some((proof,profiles)) if proof.matches_profile(profiles)
                && profiles.face_resolution==FINE_FACE_RESOLUTION && &owned==proof.owned()
                && paid.to_bits()==proof.purchase_spent().to_bits()
                && self.garage_charge_total.to_bits()==proof.charge_spent().to_bits()=>Ok(()),
            None if paid==0.0 && self.garage_charge_total==0.0
                && self.charge.iter().all(|c|c.last_confirmed_frame.is_none())=>Ok(()),
            _=>Err("garage state and exact paid receipts differ".into()),
        }
    }

    /// Mint a private full-spend proof only after every domain state agrees
    /// with the complete corresponding keyed paid records, not a subtotal
    /// asserted by the caller or a subset of the recorded purchases.
    fn prove(
        &self,industry:Option<&IndustryState>,research:Option<&GlobalResearch>,
        garage:Option<(&ValidatedGarageLedger,&FleetProfiles)>,
    )->Result<ValidatedExternalSpend,String> {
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
        self.reconcile_garage(garage)?;
        let total=self.orders.iter().map(|r|r.euros).sum::<f64>()+self.garage_charge_total;
        if !total.is_finite()||total<0.0 {return Err("external spend overflow".into());}
        Ok(ValidatedExternalSpend {total,addition_count:self.charge_count()?.checked_add(self.orders.len() as u64+14).ok_or("external count overflow")?})
    }
    fn snapshot(&self,source_frontier:u64)->LedgerSnapshot {
        LedgerSnapshot {schema:LEDGER_SCHEMA,world:self.world,forest:self.forest.clone(),
            source_frontier,orders:self.orders.clone(),charge:self.charge,garage_charge_total:self.garage_charge_total}
    }
    fn restore_snapshot(s:&LedgerSnapshot,world:WorldIdentity,forest:&ForestWorldIdentity,source:u64,profiles:&ExtendedProfiles)->Result<Self,String> {
        if s.schema!=LEDGER_SCHEMA||s.world!=world||&s.forest!=forest||s.source_frontier!=source
            || s.orders.len()>MAX_ORDERS||!s.garage_charge_total.is_finite()||s.garage_charge_total<0.0
        {
            return Err("foreign or invalid external ledger snapshot".into());
        }
        let mut ledger=Self::empty(world,forest,profiles)?;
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

/// Exact same detached tool restore + one *proven* external total. The
/// chronological live wallet can differ by roundoff from separate sums;
/// preserve exact saved bits while validating both independently.
fn restore_wallet(
    context:&CheckpointContext<'_>,forest:&ForestSave,proof:&ValidatedExternalSpend,
)->Result<LoadedGlobal,String> {
    let prepared=global_save_adapter::prepare_global_restore(
        context.profile,forest,context.asset_root,false,
    )?;
    restore_prepared_wallet(context,forest,proof,prepared)
}
fn restore_prepared_wallet(
    context:&CheckpointContext<'_>,forest:&ForestSave,proof:&ValidatedExternalSpend,
    mut prepared:global_save_adapter::PreparedGlobalRestore,
)->Result<LoadedGlobal,String> {
    let total=forest.wallet.spent;
    let tools=prepared.economy.persisted_tool_subtotal(&prepared.owned,prepared.selected)?;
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
        let Ok(mut detached)=prepared.economy.detached_tool_restore(
            forest.wallet.paid_area_m2,tool_part,&prepared.owned,prepared.selected,
        ) else {continue;};
        if external_part>0.0 && debit_actual(&mut detached,external_part).is_err(){continue;}
        if detached.persistence_terms().2.to_bits()!=total.to_bits(){continue;}
        prepared.economy=detached;
        return prepared.finish(context.profile,forest);
    }
    Err("typed external wallet cannot be restored exactly and affordably".into())
}

/// Explicit immutable capabilities for NEW extended sessions. No enabling a
/// missing historical section on restore. Selected campaign/fleet profiles
/// must come from the already frozen authoritative configuration.
pub struct ExtendedProfiles {
    pub industry:Option<IndustrySettings>,
    pub research:Option<FrozenResearchProfile>,
    pub fleet:Option<FleetProfiles>,
    pub progress_stats:bool,
    pub world_time:bool,
}
#[derive(PartialEq)]
struct FrozenBindings {
    industry:Option<Vec<u8>>, research:Option<Vec<u8>>, fleet:Option<Vec<u8>>,
    progress_stats:bool, world_time:bool,
}
impl FrozenBindings {
    fn new(profiles:&ExtendedProfiles)->Result<Self,String> {
        if (profiles.progress_stats || profiles.industry.is_some() || profiles.fleet.is_some())
            && !profiles.world_time {
            return Err("extended timed capabilities require confirmed world time".into());
        }
        Ok(Self {
            industry:profiles.industry.as_ref().map(IndustrySettings::frozen_identity_bytes).transpose()?,
            research:profiles.research.as_ref().map(FrozenResearchProfile::frozen_identity_bytes).transpose()?,
            fleet:profiles.fleet.as_ref().map(|fleet| {
                fleet.validate()?;
                if fleet.face_resolution!=FINE_FACE_RESOLUTION {
                    return Err("extended profile cannot migrate legacy fleet raster".into());
                }
                postcard::to_stdvec(fleet).map_err(|e|e.to_string())
            }).transpose()?,
            progress_stats:profiles.progress_stats,world_time:profiles.world_time,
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
    let binding=FrozenBindings::new(profiles)?;
    let base=global_checkpoint::global_checkpoint_network_profile(
        context.profile,economy,context.story_settings,
    )?;
    let mut bytes=b"ForestSurfaceV1/extended-checkpoint-profile-v3\0".to_vec();
    bytes.extend(base.to_le_bytes());
    for block in [binding.industry,binding.research,binding.fleet] {
        if let Some(block)=block {
            bytes.push(1);
            bytes.extend((block.len() as u64).to_le_bytes());
            bytes.extend(block);
        } else {bytes.push(0);}
    }
    bytes.push(u8::from(binding.progress_stats));
    bytes.push(u8::from(binding.world_time));
    let profile=checksum(&bytes);
    if profile==0 {return Err("zero extended authority profile".into());}
    Ok(profile)
}
#[derive(Clone,Debug,Serialize,Deserialize)]
struct GarageSnapshot {
    version:u32,face_resolution:u32,
    owned:[bool;5],battery:[f64;5],paid:f64,charge_cost:f64,
}
impl GarageSnapshot {
    fn capture(proof:&ValidatedGarageLedger,profiles:&FleetProfiles)->Result<Self,String> {
        if !proof.matches_profile(profiles)||profiles.face_resolution!=FINE_FACE_RESOLUTION {
            return Err("foreign garage proof profile".into());
        }
        Ok(Self {version:profiles.version,face_resolution:profiles.face_resolution,
            owned:*proof.owned(),battery:*proof.battery_kwh(),paid:proof.purchase_spent(),charge_cost:proof.charge_spent()})
    }
    fn restore(&self,profiles:&FleetProfiles)->Result<ValidatedGarageLedger,String> {
        profiles.validate_normal_garage_ledger(
            self.version,self.face_resolution,self.owned,self.battery,self.paid,self.charge_cost,
        )
    }
}
/// One optional outer envelope. The core is the exact existing bounded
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
}
pub struct ExtendedLoaded {
    pub core:LoadedGlobalCheckpoint,
    pub ledger:SharedExternalLedger,
    pub industry:Option<IndustryState>,
    pub research:Option<GlobalResearch>,
    pub garage:Option<ValidatedGarageLedger>,
    pub stats:Option<GlobalProgressStats>,
    pub time:Option<crate::global_world_time::GlobalWorldTime>,
}
pub struct ExtendedCapture<'a> {
    pub ledger:&'a SharedExternalLedger,
    pub industry:Option<&'a IndustryState>,
    pub research:Option<&'a GlobalResearch>,
    pub garage:Option<&'a ValidatedGarageLedger>,
    pub stats:Option<&'a GlobalProgressStats>,
    /// Live validated fixed time owner, not a guessed phase from wall clock.
    pub time:Option<&'a crate::global_world_time::GlobalWorldTime>,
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
)->Result<ExtendedCheckpoint,String> {
    if context.sandbox||economy.sandbox()||!sections_match(profiles,parts.industry.is_some(),
        parts.research.is_some(),parts.garage.is_some(),parts.stats.is_some(),parts.time.is_some())
    {return Err("extended checkpoint capability/normal-mode mismatch".into());}
    let actual_profile=extended_network_profile(context,economy,profiles)?;
    let world=parts.ledger.world;
    let frontier=story.last_source_sequence();
    let expected_mode=if replica.is_some(){AuthorityMode::NormalHost}else{AuthorityMode::NormalSolo};
    if ResearchAuthority::mode(owner)!=expected_mode||ProgressAuthority::mode(owner)!=expected_mode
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
        || replica.is_some_and(|r|r.world!=world)
    {
        return Err("mixed extended capture world/profile/source frontier".into());
    }
    if let Some((state,profile))=parts.industry.zip(profiles.industry.as_ref()) {
        if state.frozen_identity_bytes()?!=profile.frozen_identity_bytes()? {
            return Err("captured industry profile differs from extended immutable terms".into());
        }
    }
    if let Some((state,profile))=parts.research.zip(profiles.research.as_ref()) {
        if state.frozen_identity_bytes()?!=profile.frozen_identity_bytes()? {
            return Err("captured research profile differs from extended immutable terms".into());
        }
    }
    let proof=parts.ledger.prove(parts.industry,parts.research,parts.garage.zip(profiles.fleet.as_ref()))?;
    let marks=objects.snapshot();
    let marks=if marks.entries.is_empty()&&marks.revision==0{None}else{Some(marks)};
    let core=global_checkpoint::capture_checkpoint_payload(
        context,frost,economy,story,replica,marks,actual_profile,
    )?;
    let expected=match replica {
        Some(_)=>CheckpointExpectation::host(Some(world),frontier),
        None=>CheckpointExpectation {authority:AuthorityExpectation::Solo,minimum_source_sequence:frontier},
    };
    let loaded=restore_wallet(context,core.forest(),&proof)?;
    global_checkpoint::restore_checkpoint_structure(context,&core,expected,loaded,actual_profile)?;
    let time=parts.time.map(|t|t.snapshot());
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
    Ok(ExtendedCheckpoint {
        core,ledger:parts.ledger.snapshot(frontier),
        industry:parts.industry.map(|s|s.capture_chunk(owner)).transpose()?,
        research:parts.research.map(|s|s.capture_chunk(owner)).transpose()?,
        garage:parts.garage.zip(profiles.fleet.as_ref()).map(|(p,f)|GarageSnapshot::capture(p,f)).transpose()?,
        stats:parts.stats.map(|s|s.capture_chunk(owner)).transpose()?,time,
    })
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
    let core=global_checkpoint::encode_global_checkpoint(&cp.core)?;
    let ledger=encode_required(&cp.ledger)?;
    let garage=encode_optional(cp.garage.as_ref())?;
    let time=encode_optional(cp.time.as_ref())?;
    let sections:[&[u8];SECTION_COUNT]=[
        &core,&ledger,cp.industry.as_deref().unwrap_or(&[]),cp.research.as_deref().unwrap_or(&[]),
        &garage,cp.stats.as_deref().unwrap_or(&[]),&time,
    ];
    let limits=[MAX_FILE_BYTES,MAX_LEDGER_BYTES,MAX_INDUSTRY_BYTES,MAX_RESEARCH_BYTES,
        MAX_GARAGE_BYTES,MAX_STATS_BYTES,MAX_TIME_BYTES];
    if sections[0].is_empty()||sections[1].is_empty()
        || sections.iter().zip(limits).any(|(b,max)|b.len()>max){
        return Err("extended section exceeds codec bounds".into());
    }
    let mut payload=Vec::with_capacity(SECTION_HEADER+sections.iter().map(|b|b.len()).sum::<usize>());
    for b in sections {payload.extend((b.len() as u64).to_le_bytes());}
    for b in sections {payload.extend(b);}
    let mut bytes=Vec::with_capacity(FRAME_HEADER+payload.len());
    bytes.extend(global_checkpoint::GLOBAL_CHECKPOINT_MAGIC);
    bytes.extend(EXTENDED_SCHEMA.to_le_bytes());
    bytes.extend((payload.len() as u64).to_le_bytes());
    bytes.extend(checksum(&payload).to_le_bytes());
    bytes.extend(payload);
    Ok(bytes)
}
fn u64_at(bytes:&[u8],i:usize)->u64 {
    u64::from_le_bytes(bytes[i..i+8].try_into().expect("bounded framing"))
}
pub(crate) fn parse_extended(bytes:&[u8])->Result<ExtendedCheckpoint,String> {
    if bytes.len()<FRAME_HEADER+SECTION_HEADER||bytes.len()>MAX_EXTENDED_BYTES
        || bytes[..8]!=global_checkpoint::GLOBAL_CHECKPOINT_MAGIC
        || u16::from_le_bytes(bytes[8..10].try_into().unwrap())!=EXTENDED_SCHEMA
    {return Err("not an explicit schema-3 extended checkpoint".into());}
    let payload=&bytes[FRAME_HEADER..];
    if u64_at(bytes,10)!=payload.len() as u64||u64_at(bytes,18)!=checksum(payload) {
        return Err("extended checkpoint checksum/length mismatch".into());
    }
    let limits=[MAX_FILE_BYTES,MAX_LEDGER_BYTES,MAX_INDUSTRY_BYTES,MAX_RESEARCH_BYTES,
        MAX_GARAGE_BYTES,MAX_STATS_BYTES,MAX_TIME_BYTES];
    let mut previous=SECTION_HEADER;
    let mut sections:[&[u8];SECTION_COUNT]=[&[];SECTION_COUNT];
    for (i,max) in limits.into_iter().enumerate() {
        let n=u64_at(payload,i*8);
        if n>max as u64 {return Err("oversized extended checkpoint section".into());}
        let end=previous.checked_add(n as usize).ok_or("extended length overflow")?;
        if end>payload.len(){return Err("truncated extended section".into());}
        sections[i]=&payload[previous..end];
        previous=end;
    }
    if previous!=payload.len(){return Err("trailing extended checkpoint data".into());}
    let chunk=|i:usize|if sections[i].is_empty(){None}else{Some(sections[i].to_vec())};
    Ok(ExtendedCheckpoint {
        core:global_checkpoint::decode_checkpoint_payload(sections[0])?,
        ledger:decode_required(sections[1])?,industry:chunk(2),research:chunk(3),
        garage:decode_optional(sections[4])?,stats:chunk(5),time:decode_optional(sections[6])?,
    })
}

/// Actual restore scene witnesses, not a synthetic "all clear" placement or
/// a previous rendered pose. Outer world/layout have already been selected.
pub trait ExtendedSceneWitness {
    fn confirmed_field(&self,id:global_supply::GasFieldId,ground:bevy::math::DVec3)->bool;
    fn confirmed_building(&self,b:&global_supply::Building,link:Option<bevy::math::DVec3>)->bool;
    fn confirmed_robot(&self,id:crate::global_automation::RobotId,kind:crate::global_automation::RobotKind,ground:bevy::math::DVec3)->bool;
}

/// Read-only detached owner view used ONLY after decoding the same outer
/// typed receipt ledger, and against actual validated core frost/wallet.
/// It cannot perform any gameplay transaction or synthesize an area receipt.
struct RestoreOwner<'a,W> {
    world:WorldIdentity,forest:&'a ForestWorldIdentity,frontier:u64,mode:AuthorityMode,
    frost:&'a FrostSurface,economy:&'a ForestEconomy,ledger:&'a SharedExternalLedger,
    witness:&'a W,time:Option<WorldTimeSnapshot>,
}
impl<W:ExtendedSceneWitness> IndustryAuthority for RestoreOwner<'_,W> {
    fn world_identity(&self)->WorldIdentity{self.world}
    fn forest_identity(&self)->&ForestWorldIdentity{self.forest}
    fn confirmed_frontier(&self)->u64{self.frontier}
    fn frost(&self)->&FrostSurface{self.frost}
    fn actor_ground(&self,_:u8)->Option<bevy::math::DVec3>{None}
    fn verified_field(&self,id:global_supply::GasFieldId,ground:bevy::math::DVec3)->bool{
        self.witness.confirmed_field(id,ground)
    }
    fn verified_build(&self,_:bevy::math::DVec3,_:global_supply::BuildKind,_:Option<bevy::math::DVec3>)->bool{false}
    fn verified_restored_build(&self,b:&global_supply::Building,link:Option<bevy::math::DVec3>)->bool{
        self.witness.confirmed_building(b,link)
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
    if context.sandbox||!sections_match(profiles,cp.industry.is_some(),cp.research.is_some(),
        cp.garage.is_some(),cp.stats.is_some(),cp.time.is_some())
        || cp.ledger.world!=expected_world||cp.core.source_sequence()<expectation.minimum_source_sequence
        || cp.core.network().is_some_and(|n|n.world!=expected_world)
    {
        return Err("foreign or mismatching extended checkpoint capabilities".into());
    }
    match (expectation.authority,cp.core.network()) {
        (AuthorityExpectation::Solo,None)=>{},
        (AuthorityExpectation::Host(expected),Some(_)) if expected.is_none_or(|w|w==expected_world)=>{},
        _=>return Err("extended checkpoint authority mismatch".into()),
    }
    let prepared=global_save_adapter::prepare_global_restore(
        context.profile,cp.core.forest(),context.asset_root,false,
    )?;
    let actual_profile=extended_network_profile(context,&prepared.economy,profiles)?;
    if expected_world.profile!=actual_profile||cp.core.authority_profile()!=actual_profile{
        return Err("extended immutable profile mismatch".into());
    }
    let mode=match (expectation.authority,cp.core.network()) {
        (AuthorityExpectation::Solo,None)=>AuthorityMode::NormalSolo,
        (AuthorityExpectation::Host(expected),Some(_)) if expected.is_none_or(|w|w==expected_world)=>AuthorityMode::NormalHost,
        _=>return Err("extended checkpoint authority mismatch".into()),
    };
    let frontier=cp.core.source_sequence();
    let ledger=SharedExternalLedger::restore_snapshot(
        &cp.ledger,expected_world,context.profile.identity(),frontier,profiles,
    )?;
    let raw_time=cp.time;
    let time=raw_time.map(|t|crate::global_world_time::GlobalWorldTime::restore(actual_profile,t))
        .transpose().map_err(str::to_string)?;
    if ledger.charge.iter().any(|c|c.last_confirmed_frame.is_some_and(|f|
        raw_time.is_none_or(|t|f>t.confirmed_frame))) {
        return Err("extended charge receipt after confirmed frame".into());
    }
    let garage=cp.garage.as_ref().zip(profiles.fleet.as_ref())
        .map(|(g,f)|g.restore(f)).transpose()?;
    // No debits here: validate the exact typed domain rows against the
    // canonical detached ledger and actual scene/frost before accepting it.
    let old_owner=RestoreOwner {world:expected_world,forest:context.profile.identity(),frontier,mode,
        frost:&prepared.frost,economy:&prepared.economy,ledger:&ledger,witness,time:raw_time};
    let industry=cp.industry.as_deref().zip(profiles.industry.as_ref())
        .map(|(b,p)|IndustryState::restore_chunk(b,p,&old_owner)).transpose()?;
    if let Some(state)=industry.as_ref() {
        if raw_time.is_none_or(|t|state.last_tick().unwrap_or(0)!=t.confirmed_frame) {
            return Err("restored industry tick/time frontier mismatch".into());
        }
    }
    let research=cp.research.as_deref().zip(profiles.research.as_ref())
        .map(|(b,p)|GlobalResearch::restore_chunk(b,p,&old_owner)).transpose()?;
    let proof=ledger.prove(industry.as_ref(),research.as_ref(),garage.as_ref().zip(profiles.fleet.as_ref()))?;
    // Drop the detached pre-wallet view before restoring the complete spend.
    drop(old_owner);
    let loaded=restore_prepared_wallet(context,cp.core.forest(),&proof,prepared)?;
    let stats_owner=RestoreOwner {world:expected_world,forest:context.profile.identity(),frontier,mode,
        frost:&loaded.frost,economy:&loaded.economy,ledger:&ledger,witness,time:raw_time};
    let stats=cp.stats.as_deref().map(|b|GlobalProgressStats::restore_chunk(b,&stats_owner)).transpose()?;
    drop(stats_owner);
    let core=global_checkpoint::restore_checkpoint_structure(context,&cp.core,expectation,loaded,actual_profile)?;
    Ok(ExtendedLoaded {core,ledger,industry,research,garage,stats,time})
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

/// Before atomic replacement of an existing explicitly extended slot,
/// validate BOTH snapshots through restore_extended_checkpoint with their
/// trusted expectations and then this monotone successor relation.
pub fn validate_extended_successor(old:&ExtendedCheckpoint,new:&ExtendedCheckpoint)->Result<(),String> {
    global_checkpoint::validate_successor(&old.core,&new.core)?;
    if old.ledger.world!=new.ledger.world||old.ledger.forest!=new.ledger.forest
        || old.ledger.source_frontier>new.ledger.source_frontier
        || old.industry.is_some()!=new.industry.is_some()
        || old.research.is_some()!=new.research.is_some()
        || old.garage.is_some()!=new.garage.is_some()
        || old.stats.is_some()!=new.stats.is_some()
        || old.time.is_some()!=new.time.is_some()
        || old.ledger.orders.len()>new.ledger.orders.len()
        || !old.ledger.orders.iter().zip(&new.ledger.orders).all(|(a,b)|a.same(*b))
        || old.ledger.garage_charge_total>new.ledger.garage_charge_total
    {return Err("extended checkpoint loses/reorders accepted purchases or capability".into());}
    validate_charge_frames(&old.ledger.charge)?;
    validate_charge_frames(&new.ledger.charge)?;
    let old_latest=old.ledger.charge.iter().filter_map(|c|c.last_confirmed_frame).max().unwrap_or(0);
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
    increments.sort_unstable();
    let mut count=0u64;
    for (end,n) in increments {
        count=count.checked_add(n).ok_or("vehicle charge successor count overflow")?;
        if count>end-old_latest {return Err("impossible new global charge frame chronology".into());}
    }
    if (count==0 && old.ledger.garage_charge_total.to_bits()!=new.ledger.garage_charge_total.to_bits())
        || (count>0 && old.ledger.garage_charge_total>=new.ledger.garage_charge_total)
    {return Err("vehicle charge total not a monotone append".into());}
    if let (Some(a),Some(b))=(&old.industry,&new.industry) {
        IndustryState::validate_checkpoint_successor(a,b)?;
    }
    if let (Some(a),Some(b))=(&old.stats,&new.stats) {
        GlobalProgressStats::validate_checkpoint_successor(a,b)?;
    }
    if let (Some(a),Some(b))=(&old.time,&new.time) {
        a.validate_successor(*b).map_err(str::to_string)?;
    }
    Ok(())
}
