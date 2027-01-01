//! Native fieldbook data/command adapter for the actual E249 extension.
//! No menu replacement, alternate station, wallet, timer, frost or transport.
//! Only real scene witnesses and owner-created quotes can make an offer.
use crate::{
    global_automation::{JobId,Robot,RobotActivity,RobotId,RobotKind,RobotQuote,WorkPermit,MAX_ROUTE_CELLS},
    global_extended_checkpoint::{ExtendedSceneWitness,robot_contact_plane::FrozenRobotTrackProfile},
    global_extended_owner::{ExtendedSessionOwner,NativeIndustryScene,NativeResearchAccess},
    global_industry_state::{IndustryFrame,IndustryItem},
    global_research::{self,QuoteStatus,ResearchEffects,ResearchNode,ResearchQuote,ResearchReceipt},
    global_session_bridge::{ExternalGroundRead,GlobalSessionBridge,SessionRole},
    global_supply::{BuildKind,BuildLinks,BuildQuote,Building,BuildingId,ConsumerId,GasFieldId,ServiceNeed,ServiceRequest,ConsumedServiceGrant,InstalledServiceGrant,PowerDeliveryRead,GeneratorDeliveryRead,gas_generator::FrozenGasGeneratorTerms},
    global_world_time::ConfirmedWorldFrame,
    layout::{ForestLayout,VillageId},preview_story::VillagePresentation,
    replica::WorldIdentity,thaw::{FrostCell,FrostSurface},
};
use bevy::{math::DVec3,prelude::Resource};
use crate::locale::Language;
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone,Debug,Eq,PartialEq)]
pub(super) enum DisabledReason {
    NoSession,ReadOnlyGuest,LegacySession,ForeignOrFaultedOwner,CapabilityNotSelected,
    MissingActualScene,LocalAccessDenied,NoNativeWorkshop,NoHomeAnchor,
    InsufficientFunds,QuoteDenied(QuoteStatus),EffectConsumerMissing(&'static str),OwnerRejected(String),
}
impl DisabledReason {
    pub(super) fn label_de(&self)->String {self.label(Language::De)}
    /// A typed reason selects its localized presentation, never a parsed
    /// diagnostic or changed access/price. Unknown owner text remains exact.
    pub(super) fn label(&self,lang:Language)->String {
        let t=|de:&'static str,en:&'static str|lang.text(de,en);
        match self {
            Self::NoSession=>t("Kein aktiver Spielstand","No active session").into(),Self::ReadOnlyGuest=>t("Gast: nur bestätigte Anzeige","Guest: confirmed read only").into(),
            Self::LegacySession=>t("Nur im neuen Waldglobus verfügbar","Only available in the new forest world").into(),
            Self::ForeignOrFaultedOwner=>t("Autorität nicht verfügbar","Game authority unavailable").into(),
            Self::CapabilityNotSelected=>t("Funktion in diesem Spielstand nicht aktiviert","Feature not enabled in this save").into(),
            Self::MissingActualScene=>t("Echte Stations-/Bodenprüfung fehlt","Actual station/ground check missing").into(),
            Self::LocalAccessDenied=>t("Kein bestätigter lokaler Zugang","No confirmed local access").into(),
            Self::NoNativeWorkshop=>t("Werkstatt-/Hangar-Kauf und Geometrie noch nicht angebunden","Workshop/hangar purchase and geometry not connected").into(),
            Self::NoHomeAnchor=>t("Keine bestätigte Basis","No confirmed base").into(),Self::InsufficientFunds=>t("Zu wenig Guthaben","Insufficient funds").into(),
            Self::QuoteDenied(QuoteStatus::AlreadyOwned)=>t("Bereits erforscht","Already researched").into(),
            Self::QuoteDenied(QuoteStatus::OutOfSequence)=>t("Erst vorherigen Rang erforschen","Research the previous rank first").into(),
            Self::QuoteDenied(QuoteStatus::MissingPrerequisite)=>t("Voraussetzungen fehlen","Requirements not met").into(),
            Self::QuoteDenied(QuoteStatus::InsufficientFunds)=>t("Zu wenig Guthaben","Insufficient funds").into(),
            Self::QuoteDenied(_)=>t("Forschungsangebot nicht verfügbar","Research offer unavailable").into(),
            Self::EffectConsumerMissing(reason)=>if lang==Language::De{(*reason).into()}else{format!("Required feature unavailable: {reason}")},
            Self::OwnerRejected(e)=>if lang==Language::De{e.clone()}else{format!("Not confirmed: {e}")},
        }
    }
}
#[derive(Clone,Debug,Eq,PartialEq)]
pub(super) enum Availability {Ready,Disabled(DisabledReason)}
impl Availability {
    pub(super) fn enabled(&self)->bool {matches!(self,Self::Ready)}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) struct BookStamp {
    pub world:WorldIdentity,pub source_sequence:u64,pub confirmed_frame:Option<u64>,
}
#[derive(Clone,Debug)]
pub(super) struct HomeRead {
    pub village:VillageId,pub ground:DVec3,pub confirmed_progress:Option<VillagePresentation>,
}
#[derive(Clone,Debug)]
pub(super) struct WorkshopRead {
    pub home:Option<HomeRead>,pub workshop:Availability,pub hangar:Availability,
    // Intentionally absent: paid WorkshopStage/price aren't in this Forest owner.
}
#[derive(Clone,Debug)]
pub(super) struct SupplyBuildingRead {
    pub id:BuildingId,pub kind:BuildKind,pub ground:DVec3,pub paid_euros:Option<f64>,pub stored_kwh:Option<f64>,
}
#[derive(Clone,Copy,Debug)]
pub(super) struct GasFieldRead {pub id:GasFieldId,pub ground:DVec3}
#[derive(Clone,Debug)]
pub(super) struct FlowRead {
    pub world:WorldIdentity,pub confirmed_frame:u64,pub source_sequence:u64,pub gas:BTreeSet<BuildingId>,
    pub solar:BTreeSet<BuildingId>,pub storage:BTreeSet<BuildingId>,pub installed_power:Vec<PowerDeliveryRead>,
    pub generator_flow:Vec<GeneratorDeliveryRead>,
    pub actual_receipt_count:usize,pub actual_thawed_m2:f64,
}
impl FlowRead{
    /// Existing charge consumers may observe only accepted current generator
    /// electricity, not paid topology or inferred gas supply.
    pub(super) fn generated_power_at(&self,storage:BuildingId)->bool{
        self.generator_flow.iter().any(|r|r.storage==storage&&r.frame==self.confirmed_frame&&r.installed_kwh.is_finite()&&r.installed_kwh>0.
            &&r.consumed_l.is_finite()&&r.consumed_l>0.)
    }
}
#[derive(Clone,Debug)]
pub(super) struct SupplyRead {
    pub access:Availability,pub buildings:Vec<SupplyBuildingRead>,pub fields:Vec<GasFieldRead>,
    /// Real available topology targets, not a quoted price or placement permit.
    pub build_targets:Vec<BuildKind>,pub flow:Option<FlowRead>,
}
#[derive(Clone,Debug)]
pub(super) struct RobotRead {
    pub id:RobotId,pub kind:RobotKind,pub ground:DVec3,pub job:Option<JobId>,pub activity:RobotActivity,
    pub last_confirmed_m2:f64,pub paid_euros:Option<f64>,pub control:Availability,
}
#[derive(Clone,Debug)]
pub(super) struct RoboticsRead {pub access:Availability,pub robots:Vec<RobotRead>}
#[derive(Clone,Debug)]
pub(super) struct RankRead {pub node:ResearchNode,pub confirmed_rank:u8,pub quote:Option<ResearchQuote>,
    pub effect_installed:bool,pub access:Availability}
#[derive(Clone,Debug)]
pub(super) struct ResearchRead {pub access:Availability,pub ranks:Vec<RankRead>,pub confirmed_effect_terms:Option<ResearchEffects>}
#[derive(Clone,Debug)]
pub(super) struct IndustryBookData {
    pub stamp:Option<BookStamp>,pub confirmed_wallet_euros:Option<f64>,pub workshop:WorkshopRead,
    pub supply:SupplyRead,pub robotics:RoboticsRead,pub research:ResearchRead,pub offer:Option<OfferView>,
}
impl IndustryBookData {
    fn unavailable(reason:DisabledReason)->Self {
        let blocked=Availability::Disabled(reason);
        Self{stamp:None,confirmed_wallet_euros:None,workshop:WorkshopRead{home:None,workshop:blocked.clone(),hangar:blocked.clone()},
            supply:SupplyRead{access:blocked.clone(),buildings:vec![],fields:vec![],build_targets:vec![],flow:None},
            robotics:RoboticsRead{access:blocked.clone(),robots:vec![]},
            research:ResearchRead{access:blocked,ranks:vec![],confirmed_effect_terms:None},offer:None}
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) struct OfferId {world:WorldIdentity,serial:u64}
impl OfferId { pub(super) fn serial(self)->u64{self.serial} }
#[derive(Clone,Copy,Debug)]
pub(super) enum OfferTarget {Build{id:BuildingId,kind:BuildKind,ground:DVec3},Robot(RobotQuote)}
#[derive(Clone,Debug)]
pub(super) struct OfferView {
    pub id:OfferId,pub target:OfferTarget,pub euros:f64,pub access:Availability,
}
// Owner-created BuildQuote is not Clone/serializable. UI carries only its
// opaque ID; real placement, ID and affordability are checked once again.
enum PendingOffer {Build{key:OfferId,quote:BuildQuote},Robot{key:OfferId,quote:RobotQuote}}
impl PendingOffer {
    fn key(&self)->OfferId {match self{Self::Build{key,..}|Self::Robot{key,..}=>*key}}
    fn view(&self,balance:f64,access:Availability)->OfferView {
        let (target,euros)=match self {
            Self::Build{quote,..}=>{let b=quote.building();(OfferTarget::Build{id:b.id,kind:b.kind,ground:b.ground},quote.price())},
            Self::Robot{quote,..}=>(OfferTarget::Robot(*quote),quote.euros),
        };
        let access=if access.enabled()&&balance<euros{Availability::Disabled(DisabledReason::InsufficientFunds)}else{access};
        OfferView{id:self.key(),target,euros,access}
    }
}
#[derive(Debug)]
pub(super) enum BookAction {
    ConfirmOffer(OfferId),PurchaseRank(ResearchNode),AssignRobot{robot:RobotId,route:Vec<FrostCell>},
    PauseRobot{robot:RobotId,paused:bool},CancelRobot(RobotId),
}
struct QueuedAction {world:WorldIdentity,action:BookAction}
#[derive(Debug)]
pub(super) enum ActionOutcome {Built(BuildingId),RobotPurchased(RobotId),Rank(ResearchReceipt),Assigned(JobId),Paused,Cancelled}
#[derive(Debug)]
pub(super) struct DispatchResult {
    pub outcome:Result<ActionOutcome,String>,
    /// Real frame after the command (including accepted zero-dt debit). The
    /// outer gameplay owner still ticks remaining consumers and closes it.
    pub active_frame_after:Option<ConfirmedWorldFrame>,
}
#[derive(Resource,Default)]
pub(super) struct NativeSessionIndustry {
    world:Option<WorldIdentity>,next_offer:u64,offer:Option<PendingOffer>,queued:Option<QueuedAction>,flow:Option<FlowRead>,
}
fn stamp(bridge:&GlobalSessionBridge,owner:Option<&ExtendedSessionOwner>)->Result<BookStamp,DisabledReason>{
    if bridge.role()==SessionRole::Guest{return Err(DisabledReason::ReadOnlyGuest);}
    let world=bridge.extended_world_identity().ok_or(DisabledReason::LegacySession)?;
    let owner=owner.ok_or(DisabledReason::ForeignOrFaultedOwner)?;
    if owner.world_identity()!=world||owner.fault().is_some()||bridge.fault().is_some()
        ||owner.industry().is_some_and(|x|x.faulted())||owner.research().is_some_and(|x|x.faulted())
        ||bridge.economy().is_none_or(|e|e.sandbox()||!e.balance().is_finite()) {
        return Err(DisabledReason::ForeignOrFaultedOwner);
    }
    Ok(BookStamp{world,source_sequence:bridge.source_sequence().ok_or(DisabledReason::ForeignOrFaultedOwner)?,
        confirmed_frame:bridge.confirmed_world_time().map(|t|t.confirmed_frame)})
}
fn home(bridge:&GlobalSessionBridge,layout:Option<&ForestLayout>)->Option<HomeRead>{
    let layout=layout?;let world=bridge.profile().identity();
    if layout.seed()!=world.layout.layout_seed||layout.radius_m().to_bits()!=world.radius_m.to_bits()
        ||layout.terrain_settings()!=world.terrain.into(){return None;}
    let mut homes=layout.villages().iter().filter(|v|v.is_homebase);
    let h=homes.next()?;
    if homes.next().is_some()||h.direction.to_array().map(f64::to_bits)!=world.layout.origin_direction.map(f64::to_bits)
        ||h.clearing_radius_m.to_bits()!=world.layout.patch_half_extent_m.to_bits(){return None;}
    Some(HomeRead{village:h.id,ground:h.ground_position,confirmed_progress:bridge.story().and_then(|story|story.village(h.id.0))})
}
const MAX_NEAR_PER_KIND: usize = 8;
type NearConnector = (f64, BuildingId);

/// Fixed-size ordered top-k using exactly the previous sort key. Every real
/// row participates; the ninth and later need not be materialized or sorted.
struct NearestConnectors {
    rows: [NearConnector; MAX_NEAR_PER_KIND],
    len: usize,
}
impl NearestConnectors {
    fn new() -> Self {
        Self {
            rows: [(0., BuildingId(0)); MAX_NEAR_PER_KIND],
            len: 0,
        }
    }

    fn as_slice(&self) -> &[NearConnector] {
        &self.rows[..self.len]
    }

    fn insert(&mut self, candidate: NearConnector) {
        let at = self.as_slice().partition_point(|row| {
            row.0.total_cmp(&candidate.0).then(row.1.cmp(&candidate.1)).is_lt()
        });
        if at == MAX_NEAR_PER_KIND {
            return;
        }
        let end = self.len.min(MAX_NEAR_PER_KIND - 1);
        // Keep only the best eight, evicting the old last entry when full.
        self.rows.copy_within(at..end, at + 1);
        self.rows[at] = candidate;
        self.len = (self.len + 1).min(MAX_NEAR_PER_KIND);
    }
}

/// Limit menu targets to the nearest actual paid connectors. The fieldbook
/// is a paged view, not an all-pairs topology solver. Current geometric
/// eligibility, two routes, price and payment are checked by the real owner.
fn generator_targets(rows:&BTreeMap<BuildingId,Building>,actor:DVec3)->Vec<BuildKind>{
    if !actor.is_finite(){return Vec::new();}
    let mut gas=NearestConnectors::new();let mut storage=NearestConnectors::new();
    for (&id,b) in rows{
        let d=actor.distance_squared(b.ground);if !d.is_finite(){continue;}
        match b.kind{BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}=>gas.insert((d,id)),
            BuildKind::Speicher=>storage.insert((d,id)),_=>{}}
    }
    let mut targets=Vec::new();
    for &(_,from) in gas.as_slice(){for &(_,speicher) in storage.as_slice(){
        // Both actual route legs must fit the native local 16m scale; a
        // generous chord cutoff removes only clearly unrelated pairs.
        if rows[&from].ground.distance_squared(rows[&speicher].ground)<=34.*34.{targets.push(BuildKind::GasGenerator{from,speicher});}
    }}
    targets
}

#[cfg(test)]
mod generator_target_tests {
    use super::*;

    // Original full sort and cutoff, using the concrete Building/BuildingId
    // and BuildKind types. Fixtures are synthetic, not a live paid ledger.
    fn full_sort_reference(rows: &BTreeMap<BuildingId, Building>, actor: DVec3) -> Vec<BuildKind> {
        if !actor.is_finite() {
            return Vec::new();
        }
        let mut gas = Vec::new();
        let mut storage = Vec::new();
        for (&id, b) in rows {
            let d = actor.distance_squared(b.ground);
            if !d.is_finite() {
                continue;
            }
            match b.kind {
                BuildKind::Gasanschluss { .. } | BuildKind::Pipeline { .. } => gas.push((d, id)),
                BuildKind::Speicher => storage.push((d, id)),
                _ => {}
            }
        }
        let by_distance = |a: &(f64, BuildingId), b: &(f64, BuildingId)| {
            a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
        };
        gas.sort_by(by_distance);
        storage.sort_by(by_distance);
        let mut targets = Vec::new();
        for &(_, from) in gas.iter().take(8) {
            for &(_, speicher) in storage.iter().take(8) {
                if rows[&from].ground.distance_squared(rows[&speicher].ground) <= 34. * 34. {
                    targets.push(BuildKind::GasGenerator { from, speicher });
                }
            }
        }
        targets
    }

    fn add(
        rows: &mut BTreeMap<BuildingId, Building>,
        id: u32,
        kind: BuildKind,
        ground: DVec3,
    ) {
        let id = BuildingId(id);
        assert!(rows.insert(id, Building { id, kind, ground }).is_none());
    }

    #[test]
    fn generator_top_k_keeps_exact_tie_ids_and_pair_order() {
        let mut rows = BTreeMap::new();
        for i in (0u32..18).rev() {
            let kind = if i % 2 == 0 {
                BuildKind::Gasanschluss { field: GasFieldId(i) }
            } else {
                BuildKind::Pipeline { from: BuildingId(100 + (i - 1) * 3) }
            };
            add(&mut rows, 100 + 3 * i, kind, DVec3::new(0., 2., 0.));
            add(&mut rows, 500 + 7 * i, BuildKind::Speicher, DVec3::new(0., 3., 0.));
        }
        let expected = (0u32..8).flat_map(|i| (0u32..8).map(move |j| {
            BuildKind::GasGenerator {
                from: BuildingId(100 + 3 * i),
                speicher: BuildingId(500 + 7 * j),
            }
        })).collect::<Vec<_>>();
        let got = generator_targets(&rows, DVec3::ZERO);
        assert_eq!(got, expected);
        assert_eq!(got, full_sort_reference(&rows, DVec3::ZERO));
    }

    #[test]
    fn generator_top_k_matches_reference_with_mixed_distances_and_nonfinite_rows() {
        let mut rows = BTreeMap::new();
        for i in 0u32..120 {
            let pos = DVec3::new(
                f64::from((i * 13 + 19) % 71) - 35.,
                f64::from((i * 5 + 2) % 7),
                f64::from((i * 37 + 3) % 43) - 21.,
            );
            let kind = match i % 4 {
                0 => BuildKind::Gasanschluss { field: GasFieldId(i) },
                1 => BuildKind::Pipeline { from: BuildingId(1000 + 2 * (i - 1)) },
                2 => BuildKind::Speicher,
                _ => BuildKind::Solarzelle { speicher: BuildingId(1000 + 2 * (i - 1)) },
            };
            add(&mut rows, 1000 + 2 * i, kind, pos);
        }
        add(&mut rows, 1, BuildKind::Gasanschluss { field: GasFieldId(0) }, DVec3::splat(f64::NAN));
        add(&mut rows, 2, BuildKind::Speicher, DVec3::splat(f64::INFINITY));
        // Even finite coordinates whose squared distance overflows are rejected.
        add(&mut rows, 3, BuildKind::Speicher, DVec3::splat(f64::MAX));
        add(&mut rows, 4, BuildKind::GasGenerator { from: BuildingId(1000), speicher: BuildingId(1004) }, DVec3::ZERO);
        for actor in [
            DVec3::ZERO, DVec3::new(-8., 1., 7.), DVec3::new(32., 0., -19.),
            DVec3::splat(f64::NAN), DVec3::splat(f64::INFINITY), DVec3::splat(f64::MAX),
        ] {
            let expected = full_sort_reference(&rows, actor);
            let got = generator_targets(&rows, actor);
            assert_eq!(got, expected);
            assert!(got.len() <= 64);
        }
    }

    #[test]
    fn generator_top_k_preserves_inclusive_cutoff_and_does_not_backfill() {
        let mut rows = BTreeMap::new();
        add(&mut rows, 1, BuildKind::Gasanschluss { field: GasFieldId(1) }, DVec3::ZERO);
        add(&mut rows, 2, BuildKind::Speicher, DVec3::new(34., 0., 0.));
        add(&mut rows, 3, BuildKind::Speicher, DVec3::new(34.0000001, 0., 0.));
        let got = generator_targets(&rows, DVec3::ZERO);
        assert_eq!(got, full_sort_reference(&rows, DVec3::ZERO));
        assert_eq!(got, vec![BuildKind::GasGenerator {
            from: BuildingId(1), speicher: BuildingId(2),
        }]);

        rows.clear();
        add(&mut rows, 1, BuildKind::Gasanschluss { field: GasFieldId(1) }, DVec3::new(32., 0., 0.));
        for i in 0u32..8 {
            add(&mut rows, 10 + i, BuildKind::Speicher, DVec3::new(-3. - f64::from(i), 0., 0.));
        }
        // Ninth by actor distance, but close enough to the gas connector.
        // Old behavior applies the cutoff AFTER top-k, so no backfill.
        add(&mut rows, 99, BuildKind::Speicher, DVec3::new(15., 0., 0.));
        let got = generator_targets(&rows, DVec3::ZERO);
        assert_eq!(got, full_sort_reference(&rows, DVec3::ZERO));
        assert!(got.is_empty());
    }
}

/// Only the actual frozen Solo generator or explicitly selected V19 Host.
/// The common V17 station/Fleet/track binding is insufficient: it has no
/// generator terms and must keep its historical quote/read/flow semantics.
/// This is only an adapter guard; the owner still checks the exact original
/// scene, two physical links, purchase ledger and current canonical frame.
fn generator_owner_current(bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner)->bool{
    let Some(expected)=owner.generator_terms() else{return false;};
    if bridge.extended_world_identity()!=Some(owner.world_identity())||bridge.fault().is_some()||owner.fault().is_some()
        ||owner.station_activation_pending()||bridge.station_solo_pending()||bridge.hd_network_quarantined()
        ||!owner.storage_power_enabled()||!owner.combined_station_industry_enabled()
        ||!owner.industry().is_some_and(|i|i.generator_enabled()&&i.generator_terms()==Some(expected)){return false;}
    match bridge.role(){
        SessionRole::Solo=>!owner.hd_combined_generator_network_selected()&&bridge.hd_combined_generator_network_terms().is_none(),
        SessionRole::Host=>owner.hd_combined_generator_network_selected()&&owner.robot_power_enabled()
            &&bridge.network_world()==Some(owner.world_identity())&&bridge.hd_combined_network_terms().is_some()
            &&expected.frozen_identity_bytes().is_ok_and(|bytes|bridge.hd_combined_generator_network_terms()==Some(bytes.as_slice())),
        SessionRole::Guest=>false,
    }
}
fn scene_access(bridge:&GlobalSessionBridge,scene:Option<&dyn NativeIndustryScene>)->Availability {
    match scene {None=>Availability::Disabled(DisabledReason::MissingActualScene),
        Some(s) if s.local_actor_ground(bridge).is_none()=>Availability::Disabled(DisabledReason::LocalAccessDenied),
        Some(_)=>Availability::Ready}
}
impl NativeSessionIndustry {
    /// On every world/lifecycle replacement discard previous true quotes,
    /// UI command and old flow. No admission has been allocated by UI caching.
    pub(super) fn clear(&mut self){self.world=None;self.offer=None;self.queued=None;self.flow=None;}
    fn sync_world(&mut self,world:WorldIdentity){if self.world!=Some(world){self.clear();self.world=Some(world);}}
    fn checked(&mut self,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner)->Result<BookStamp,String>{
        match stamp(bridge,Some(owner)){Ok(s)=>{self.sync_world(s.world);Ok(s)},Err(e)=>{self.clear();Err(e.label_de())}}
    }
    fn offer_key(&mut self,world:WorldIdentity)->Result<OfferId,String>{
        self.next_offer=self.next_offer.checked_add(1).ok_or("fieldbook offer serial exhausted")?;
        Ok(OfferId{world,serial:self.next_offer})
    }
    /// Call only from an active/open fieldbook's presentation pass after
    /// its real owner frame. None/read-only is explicit, never a fake zero
    /// wallet, price, robot or workshop upgrade.
    pub(super) fn snapshot(&self,bridge:Option<&GlobalSessionBridge>,owner:Option<&ExtendedSessionOwner>,
        layout:Option<&ForestLayout>,scene:Option<&dyn NativeIndustryScene>,research_access:Option<&dyn NativeResearchAccess>)->IndustryBookData {
        let Some(bridge)=bridge else{return IndustryBookData::unavailable(DisabledReason::NoSession);};
        let stamp=match stamp(bridge,owner){Ok(s)=>s,Err(reason)=>return IndustryBookData::unavailable(reason)};
        let owner=owner.expect("validated actual owner");
        let balance=bridge.economy().expect("validated actual wallet").balance();
        let blocked=Availability::Disabled(DisabledReason::CapabilityNotSelected);
        let home=home(bridge,layout);
        let station=Availability::Disabled(if home.is_some(){DisabledReason::NoNativeWorkshop}else{DisabledReason::NoHomeAnchor});
        let mut data=IndustryBookData{stamp:Some(stamp),confirmed_wallet_euros:Some(balance),
            workshop:WorkshopRead{home,workshop:station.clone(),hangar:station},
            supply:SupplyRead{access:blocked.clone(),buildings:vec![],fields:vec![],build_targets:vec![],flow:None},
            robotics:RoboticsRead{access:blocked.clone(),robots:vec![]},
            research:ResearchRead{access:blocked,ranks:vec![],confirmed_effect_terms:None},offer:None};
        if let Some(industry)=owner.industry(){
            let supply=industry.supply();let access=scene_access(bridge,scene);
            let mut building_paid=BTreeMap::new();let mut robot_paid=BTreeMap::new();
            for row in industry.paid_orders(){match row.item{
                IndustryItem::Building{id,..}=>{building_paid.insert(id,row.euros);},
                IndustryItem::Robot{id,..}=>{robot_paid.insert(id,row.euros);},
            }}
            data.supply.access=access.clone();data.robotics.access=access.clone();
            let connected:BTreeSet<_>=supply.buildings().values().filter_map(|b|match b.kind{BuildKind::Gasanschluss{field}=>Some(field),_=>None}).collect();
            data.supply.fields=supply.revealed_fields().iter().map(|(&id,&ground)|GasFieldRead{id,ground}).collect();
            data.supply.build_targets.push(BuildKind::Speicher);
            data.supply.build_targets.extend(data.supply.fields.iter().filter(|f|!connected.contains(&f.id)).map(|f|BuildKind::Gasanschluss{field:f.id}));
            for (&id,b) in supply.buildings(){
                data.supply.buildings.push(SupplyBuildingRead{id,kind:b.kind,ground:b.ground,paid_euros:building_paid.get(&id).copied(),stored_kwh:supply.stored_kwh(id)});
                match b.kind{BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}=>data.supply.build_targets.push(BuildKind::Pipeline{from:id}),
                    BuildKind::Speicher=>data.supply.build_targets.push(BuildKind::Solarzelle{speicher:id}),_=>{}}
            }
            if generator_owner_current(bridge,owner){
                if let Some(actor)=scene.filter(|s|s.confirmed_generator_profile(bridge.profile().identity(),owner.generator_terms()))
                    .and_then(|s|s.local_actor_ground(bridge)){
                    data.supply.build_targets.extend(generator_targets(supply.buildings(),actor));
                }
            }
            for (&id,r) in industry.robots().robots(){
                let control=if !access.enabled(){access.clone()}else if scene.is_some_and(|s|s.local_robot_control(bridge,id)){Availability::Ready}
                    else{Availability::Disabled(DisabledReason::LocalAccessDenied)};
                data.robotics.robots.push(RobotRead{id,kind:r.kind,ground:r.ground,job:r.job(),activity:r.activity,last_confirmed_m2:r.last_confirmed_m2,
                    paid_euros:robot_paid.get(&id).copied(),control});
            }
            data.supply.flow=self.flow.as_ref().filter(|f|f.world==stamp.world&&Some(f.confirmed_frame)==stamp.confirmed_frame
                &&f.source_sequence==stamp.source_sequence&&Some(f.confirmed_frame)==industry.last_tick()
                &&(f.generator_flow.is_empty()||generator_owner_current(bridge,owner))).cloned();
            data.offer=self.offer.as_ref().filter(|q|q.key().world==stamp.world
                &&(!matches!(q,PendingOffer::Build{quote,..} if matches!(quote.building().kind,BuildKind::GasGenerator{..}))
                    ||generator_owner_current(bridge,owner))).map(|q|q.view(balance,access.clone()));
        }
        if let Some(research)=owner.research(){
            data.research.access=if research_access.is_some(){Availability::Ready}else{Availability::Disabled(DisabledReason::MissingActualScene)};
            data.research.confirmed_effect_terms=owner.research_effects();
            for node in global_research::all_nodes(){
                let confirmed_rank=research.rank(node.track);let consumer_issue=owner.research_consumer_issue(node.track);
                let (quote,access)=match owner.research_quote(bridge,node){
                    Ok(q)=>{
                        let access=if let Some(reason)=consumer_issue{Availability::Disabled(DisabledReason::EffectConsumerMissing(reason))}
                            else if research_access.is_none(){Availability::Disabled(DisabledReason::MissingActualScene)}
                            else if !research_access.is_some_and(|a|a.local_rank_access(bridge,node)){Availability::Disabled(DisabledReason::LocalAccessDenied)}
                            else if node.track==global_research::ResearchTrack::Geology&&!research_access.is_some_and(|a|a.scanner_ready(bridge)){Availability::Disabled(DisabledReason::MissingActualScene)}
                            else if (node.track==global_research::ResearchTrack::Robotics||node.track==global_research::ResearchTrack::Engineering&&owner.paged_robot_research_enabled())&&!research_access.is_some_and(|a|a.robot_support_ready(bridge,owner.robot_track_profile())){Availability::Disabled(DisabledReason::MissingActualScene)}
                            else if q.status==QuoteStatus::Ready{Availability::Ready}else{Availability::Disabled(DisabledReason::QuoteDenied(q.status))};
                        (Some(q),access)
                    }
                    Err(e)=>(None,Availability::Disabled(DisabledReason::OwnerRejected(e))),
                };
                data.research.ranks.push(RankRead{node,confirmed_rank,quote,effect_installed:consumer_issue.is_none(),access});
            }
        }
        data
    }
    /// The supplied point must be the actual native scene-picked ground
    /// body point. The real owner rechecks actor reach, terrain/occupancy,
    /// complete cable/pipe path, topology and exact frozen price.
    pub(super) fn quote_build(&mut self,bridge:&mut GlobalSessionBridge,owner:&mut ExtendedSessionOwner,
        scene:&mut dyn NativeIndustryScene,kind:BuildKind,actual_ground:DVec3)->Result<OfferView,String> {
        let stamp=self.checked(bridge,owner)?;
        if self.queued.is_some(){return Err("fieldbook command already queued".into());}
        self.offer=None;
        if matches!(kind,BuildKind::GasGenerator{..})&&(!generator_owner_current(bridge,owner)||!bridge.topology_mutation_quote_allowed()){
            return Err("selected local generator source or unlocked paid topology unavailable".into());
        }
        let mut scene=SceneRef{inner:scene};
        let quote=owner.quote_build(bridge,&mut scene,kind,actual_ground)?;
        let key=self.offer_key(stamp.world)?;
        let pending=PendingOffer::Build{key,quote};
        let view=pending.view(bridge.economy().ok_or("actual wallet unavailable")?.balance(),Availability::Ready);
        self.offer=Some(pending);Ok(view)
    }
    pub(super) fn quote_robot(&mut self,bridge:&mut GlobalSessionBridge,owner:&mut ExtendedSessionOwner,
        scene:&mut dyn NativeIndustryScene,kind:RobotKind,actual_ground:DVec3)->Result<OfferView,String> {
        let stamp=self.checked(bridge,owner)?;
        if self.queued.is_some(){return Err("fieldbook command already queued".into());}
        self.offer=None;
        let mut scene=SceneRef{inner:scene};
        let quote=owner.quote_robot(bridge,&mut scene,kind,actual_ground)?;
        let key=self.offer_key(stamp.world)?;
        let pending=PendingOffer::Robot{key,quote};
        let view=pending.view(bridge.economy().ok_or("actual wallet unavailable")?.balance(),Availability::Ready);
        self.offer=Some(pending);Ok(view)
    }
    /// Exact stable actual quoted row, not a UI-supplied ID or price.
    pub(super) fn mutation_target(&self,id:OfferId)->Option<crate::global_session_bridge::TopologyMutationTarget>{
        use crate::global_session_bridge::TopologyMutationTarget as Target;
        let offer=self.offer.as_ref().filter(|o|o.key()==id)?;
        Some(match offer{
            PendingOffer::Build{quote,..}=>Target::Building(quote.building().id.0),
            PendingOffer::Robot{quote,..}=>Target::Robot(quote.id.0),
        })
    }
    pub(super) fn cancel_offer(&mut self,id:OfferId)->bool {
        if self.offer.as_ref().is_none_or(|q|q.key()!=id){return false;}
        if self.queued.as_ref().is_some_and(|q|matches!(&q.action,BookAction::ConfirmOffer(other) if *other==id)) {self.queued=None;}
        self.offer=None;true
    }
    /// One actual button/intent at a time; presentation refresh never queues
    /// or pays. UI carries no price, order ID, player ID or host authority.
    pub(super) fn queue(&mut self,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,action:BookAction)->Result<(),String>{
        let stamp=self.checked(bridge,owner)?;
        if self.queued.is_some(){return Err("fieldbook command already queued".into());}
        match &action {
            BookAction::ConfirmOffer(id) if id.world!=stamp.world||self.offer.as_ref().is_none_or(|v|v.key()!=*id)=>{
                return Err("stale or foreign placement offer".into());
            }
            BookAction::PurchaseRank(_) if owner.research().is_none()=>return Err("research capability unavailable".into()),
            BookAction::AssignRobot{route,..} if !(2..=MAX_ROUTE_CELLS).contains(&route.len())=>return Err("invalid bounded robot route".into()),
            BookAction::ConfirmOffer(_)|BookAction::AssignRobot{..}|BookAction::PauseRobot{..}|BookAction::CancelRobot(_)
                if owner.industry().is_none()=>return Err("industry capability unavailable".into()),
            _=>{},
        }
        self.queued=Some(QueuedAction{world:stamp.world,action});Ok(())
    }
    /// Consume the one queued UI action against the actual local owner.
    /// Denials remain explicit, and the returned actual frame (if any) must
    /// finish with the other real consumers before a save or next tick.
    pub(super) fn dispatch_pending_with_fleet(&mut self,bridge:&mut GlobalSessionBridge,owner:&mut ExtendedSessionOwner,
        scene:Option<&mut dyn NativeIndustryScene>,research_access:Option<&dyn NativeResearchAccess>,fleet:Option<&mut crate::fleet::Fleet>)->Option<DispatchResult> {
        let queued=self.queued.take()?;
        let outcome=(||{
            let stamp=self.checked(bridge,owner)?;
            if queued.world!=stamp.world {return Err("fieldbook command belongs to another world".into());}
            match queued.action {
                BookAction::PurchaseRank(node)=>{
                    let access=ResearchRef{inner:research_access.ok_or("actual local research access missing")?};
                    owner.purchase_local_rank(bridge,node,&access,fleet).map(ActionOutcome::Rank)
                }
                BookAction::ConfirmOffer(id)=>{
                    let offer=self.offer.take().ok_or("placement offer no longer present")?;
                    if offer.key()!=id||id.world!=stamp.world{return Err("stale placement offer".into());}
                    let mut scene=SceneRef{inner:scene.ok_or("actual placement scene missing")?};
                    match offer {
                        PendingOffer::Build{quote,..}=>{
                            if matches!(quote.building().kind,BuildKind::GasGenerator{..})&&(!generator_owner_current(bridge,owner)||!bridge.topology_mutation_quote_allowed()){
                                return Err("selected local generator source/topology changed; request a new offer".into());
                            }
                            owner.buy_building(bridge,&mut scene,quote).map(ActionOutcome::Built)
                        },
                        PendingOffer::Robot{quote,..}=>{
                            let actual=owner.quote_robot(bridge,&mut scene,quote.kind,quote.ground)?;
                            if !same_robot_quote(quote,actual){return Err("robot quote changed; request a new offer".into());}
                            owner.buy_robot(bridge,&mut scene,actual.kind,actual.ground).map(ActionOutcome::RobotPurchased)
                        }
                    }
                }
                BookAction::AssignRobot{robot,route}=>{
                    let mut scene=SceneRef{inner:scene.ok_or("actual robot scene missing")?};
                    owner.assign_robot(bridge,&mut scene,robot,route).map(ActionOutcome::Assigned)
                }
                BookAction::PauseRobot{robot,paused}=>{
                    let mut scene=SceneRef{inner:scene.ok_or("actual robot scene missing")?};
                    owner.pause_robot(bridge,&mut scene,robot,paused).map(|_|ActionOutcome::Paused)
                }
                BookAction::CancelRobot(robot)=>{
                    let mut scene=SceneRef{inner:scene.ok_or("actual robot scene missing")?};
                    owner.cancel_robot(bridge,&mut scene,robot).map(|_|ActionOutcome::Cancelled)
                }
            }
        })();
        Some(DispatchResult{outcome,active_frame_after:bridge.extended_active_frame()})
    }
    /// Real native scanner/discovery path only; not a UI 'invent resource'
    /// button. IndustryState verifies the revealed ID and actual anchor.
    pub(super) fn confirmed_field_discovery(&mut self,bridge:&mut GlobalSessionBridge,owner:&mut ExtendedSessionOwner,
        scene:&mut dyn NativeIndustryScene,id:GasFieldId,ground:DVec3)->Result<(),String> {
        self.checked(bridge,owner)?;let mut scene=SceneRef{inner:scene};owner.reveal_field(bridge,&mut scene,id,ground)
    }
    /// Actual current owner-frame charge view for HUD/fieldbook readers;
    /// stale world/source/frame data is never labeled an active transfer.
    pub(super) fn current_power(&self,bridge:&GlobalSessionBridge)->Option<&[PowerDeliveryRead]>{
        let read=self.flow.as_ref()?;
        let local=bridge.role()==SessionRole::Solo||bridge.role()==SessionRole::Host
            &&bridge.hd_combined_generator_network_terms().is_some()&&!bridge.hd_network_quarantined()
            &&bridge.network_world()==Some(read.world)&&bridge.extended_active_frame().is_none();
        (local&&bridge.fault().is_none()&&bridge.extended_world_identity()==Some(read.world)
            &&bridge.source_sequence()==Some(read.source_sequence)&&bridge.confirmed_world_time().is_some_and(|t|t.confirmed_frame==read.confirmed_frame))
            .then_some(read.installed_power.as_slice())
    }
    /// Presentation-only actual completed local owner flow. Guest topology
    /// V15 has no authenticated live service-flow lane; never infer one.
    pub(super) fn current_completed_flow(&self,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner)->Option<&FlowRead>{
        let read=self.flow.as_ref()?;
        let industry=owner.industry()?;
        (matches!(bridge.role(),SessionRole::Solo|SessionRole::Host)&&bridge.fault().is_none()&&owner.fault().is_none()
            &&!owner.station_activation_pending()&&!industry.faulted()&&owner.world_identity()==read.world
            &&bridge.extended_world_identity()==Some(read.world)&&bridge.source_sequence()==Some(read.source_sequence)
            &&bridge.extended_active_frame().is_none()&&industry.last_tick()==Some(read.confirmed_frame)
            &&(read.generator_flow.is_empty()||generator_owner_current(bridge,owner))
            &&bridge.confirmed_world_time().is_some_and(|t|t.confirmed_frame==read.confirmed_frame)).then_some(read)
    }
    /// Exactly the still-open actual owner frame (including true zero-dt
    /// committed purchases), the caller's actual sunlight/scene, one domain
    /// tick. No wallclock or second receipt path. The caller closes the
    /// global frame only AFTER fleet/industry/direct+external stats complete.
    pub(super) fn tick_industry(&mut self,bridge:&mut GlobalSessionBridge,owner:&mut ExtendedSessionOwner,
        scene:Option<&mut dyn NativeIndustryScene>)->Result<Option<IndustryFrame>,String> {
        let stamp=self.checked(bridge,owner)?;
        if owner.industry().is_none(){self.flow=None;return Ok(None);}
        let Some(frame)=bridge.extended_active_frame() else{return Ok(None);};
        let generator_current=generator_owner_current(bridge,owner);
        if (owner.generator_terms().is_some()||owner.hd_combined_generator_network_selected()
            ||bridge.hd_combined_generator_network_terms().is_some())&&!generator_current{
            return Err("selected actual generator/robot power owner differs from frozen local session".into());
        }
        let mut scene=SceneRef{inner:scene.ok_or("selected industry lacks actual native scene/consumer adapter")?};
        let actual=owner.tick_industry(bridge,&mut scene,frame)?;
        if let Some(result)=actual.as_ref(){
            let m2=result.receipts.iter().map(|d|d.newly_thawed_m2).sum::<f64>();
            if !m2.is_finite()||m2<0.0{return Err("actual industry receipt total invalid".into());}
            let installed_power=result.installed_power.clone();
            if installed_power.iter().any(|r|r.frame!=frame.frame||!r.withdrawn_kwh.is_finite()||!r.installed_kwh.is_finite()
                ||r.installed_kwh<=0.||r.installed_kwh>r.withdrawn_kwh){return Err("invalid actual storage power readback".into());}
            let generator_flow=result.generator_flow.clone();
            let rows=owner.industry().ok_or("actual industry owner missing after tick")?.supply().buildings();
            let mut seen=BTreeSet::new();
            if generator_flow.len()>512||!generator_flow.is_empty()&&!generator_current
                ||generator_flow.iter().any(|r|r.frame!=frame.frame||!seen.insert(r.generator)||!r.consumed_l.is_finite()||r.consumed_l<=0.
                    ||!r.installed_kwh.is_finite()||r.installed_kwh<=0.
                    ||rows.get(&r.generator).is_none_or(|b|b.kind!=(BuildKind::GasGenerator{from:r.gas_from,speicher:r.storage}))
                    ||rows.get(&r.storage).is_none_or(|b|b.kind!=BuildKind::Speicher)
                    ||rows.get(&r.gas_from).is_none_or(|b|!matches!(b.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}))
                    ||rows.get(&r.root).is_none_or(|b|!matches!(b.kind,BuildKind::Gasanschluss{..}))
                    ||!result.gas_flow.contains(&r.gas_from)||!result.gas_flow.contains(&r.root)){
                return Err("invalid actual selected generator delivery readback".into());
            }
            self.flow=Some(FlowRead{world:stamp.world,confirmed_frame:frame.frame,source_sequence:bridge.source_sequence().ok_or("actual industry source missing after tick")?,gas:result.gas_flow.clone(),
                solar:result.solar_flow.clone(),storage:result.storage_flow.clone(),installed_power,generator_flow,actual_receipt_count:result.receipts.len(),actual_thawed_m2:m2});
        }
        Ok(actual)
    }
}
fn same_robot_quote(a:RobotQuote,b:RobotQuote)->bool {
    a.id==b.id&&a.kind==b.kind&&a.ground.to_array().map(f64::to_bits)==b.ground.to_array().map(f64::to_bits)
        &&a.euros.to_bits()==b.euros.to_bits()&&a.width_m.to_bits()==b.width_m.to_bits()
        &&a.speed_m_s.to_bits()==b.speed_m_s.to_bits()
}
// Borrow the actual scene/access adapter supplied by the existing game.
// These object-safe shims merely preserve the owner's generic typed API;
// no alternate policy/witness, simulation or ownership is introduced.
struct ResearchRef<'a>{inner:&'a dyn NativeResearchAccess}
impl NativeResearchAccess for ResearchRef<'_>{
    fn local_rank_access(&self,bridge:&GlobalSessionBridge,node:ResearchNode)->bool{self.inner.local_rank_access(bridge,node)}
    fn scanner_ready(&self,bridge:&GlobalSessionBridge)->bool{self.inner.scanner_ready(bridge)}
    fn robot_ready(&self,bridge:&GlobalSessionBridge)->bool{self.inner.robot_ready(bridge)}
    fn robot_support_ready(&self,bridge:&GlobalSessionBridge,expected:Option<&FrozenRobotTrackProfile>)->bool{self.inner.robot_support_ready(bridge,expected)}
}
struct SceneRef<'a>{inner:&'a mut dyn NativeIndustryScene}
impl ExtendedSceneWitness for SceneRef<'_>{
    fn confirmed_field(&self,id:GasFieldId,ground:DVec3)->bool{self.inner.confirmed_field(id,ground)}
    fn confirmed_building(&self,b:&Building,link:Option<DVec3>)->bool{self.inner.confirmed_building(b,link)}
    fn confirmed_robot(&self,id:RobotId,kind:RobotKind,ground:DVec3)->bool{self.inner.confirmed_robot(id,kind,ground)}
    fn confirmed_saved_field(&self,id:GasFieldId,ground:DVec3,frost:&FrostSurface)->bool{self.inner.confirmed_saved_field(id,ground,frost)}
    fn confirmed_saved_building(&self,b:&Building,link:Option<DVec3>,frost:&FrostSurface)->bool{self.inner.confirmed_saved_building(b,link,frost)}
    fn confirmed_saved_building_links(&self,b:&Building,links:BuildLinks,rows:&BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{self.inner.confirmed_saved_building_links(b,links,rows,frost)}
    fn confirmed_generator_profile(&self,forest:&crate::save::ForestWorldIdentity,expected:Option<FrozenGasGeneratorTerms>)->bool{self.inner.confirmed_generator_profile(forest,expected)}
    fn confirmed_saved_topology(&self,rows:&[Building],frost:&FrostSurface)->bool{self.inner.confirmed_saved_topology(rows,frost)}
    fn confirmed_scanner_catalogue(&self,forest:&crate::save::ForestWorldIdentity)->bool{self.inner.confirmed_scanner_catalogue(forest)}
    fn confirmed_robot_consumer(&self,forest:&crate::save::ForestWorldIdentity)->bool{self.inner.confirmed_robot_consumer(forest)}
    fn confirmed_robot_support_profile(&self,forest:&crate::save::ForestWorldIdentity,expected:Option<&FrozenRobotTrackProfile>)->bool{self.inner.confirmed_robot_support_profile(forest,expected)}
    fn confirmed_saved_robot_topology(&self,robots:&BTreeMap<RobotId,Robot>,buildings:&BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{self.inner.confirmed_saved_robot_topology(robots,buildings,frost)}
}
impl NativeIndustryScene for SceneRef<'_>{
    fn local_actor_ground(&self,bridge:&GlobalSessionBridge)->Option<DVec3>{self.inner.local_actor_ground(bridge)}
    fn verified_build(&self,ground:DVec3,kind:BuildKind,link:Option<DVec3>)->bool{self.inner.verified_build(ground,kind,link)}
    fn verified_build_links(&self,ground:DVec3,kind:BuildKind,links:BuildLinks,rows:&BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{self.inner.verified_build_links(ground,kind,links,rows,frost)}
    fn verified_robot_ground(&self,id:Option<RobotId>,kind:RobotKind,ground:DVec3)->bool{self.inner.verified_robot_ground(id,kind,ground)}
    fn verified_robot_ground_with_frost(&self,id:Option<RobotId>,kind:RobotKind,ground:DVec3,frost:&FrostSurface)->bool{self.inner.verified_robot_ground_with_frost(id,kind,ground,frost)}
    fn combined_host_robot_source(&self,bridge:&GlobalSessionBridge,expected:&FrozenRobotTrackProfile)->bool{
        self.inner.combined_host_robot_source(bridge,expected)
    }
    fn combined_host_robot_work_source(&self,bridge:&GlobalSessionBridge,expected:&FrozenRobotTrackProfile)->bool{self.inner.combined_host_robot_work_source(bridge,expected)}
    fn topology_mutation_peer_clear(&self,bridge:&GlobalSessionBridge,target:crate::global_session_bridge::TopologyMutationTarget)->bool{self.inner.topology_mutation_peer_clear(bridge,target)}
    fn local_robot_purchase(&self,bridge:&GlobalSessionBridge,kind:RobotKind,ground:DVec3)->bool{self.inner.local_robot_purchase(bridge,kind,ground)}
    fn local_robot_control(&self,bridge:&GlobalSessionBridge,id:RobotId)->bool{self.inner.local_robot_control(bridge,id)}
    fn verified_job_route(&self,bridge:&GlobalSessionBridge,id:RobotId,route:&[FrostCell])->bool{self.inner.verified_job_route(bridge,id,route)}
    fn service_requests(&self,bridge:&GlobalSessionBridge,tick:u64,dt:f64)->Result<Vec<ServiceRequest>,String>{self.inner.service_requests(bridge,tick,dt)}
    fn apply_service(&mut self,tick:u64,consumer:ConsumerId,delivered:ServiceNeed)->Result<(),String>{self.inner.apply_service(tick,consumer,delivered)}
    fn apply_grant(&mut self,grant:ConsumedServiceGrant)->Result<InstalledServiceGrant,String>{self.inner.apply_grant(grant)}
    fn work_permits(&self,bridge:&GlobalSessionBridge,tick:u64,dt:f64,robots:&BTreeMap<RobotId,Robot>)->Result<Vec<WorkPermit>,String>{self.inner.work_permits(bridge,tick,dt,robots)}
    fn traverse_robot(&self,id:RobotId,kind:RobotKind,from:DVec3,toward:DVec3,seconds:f64)->Option<DVec3>{self.inner.traverse_robot(id,kind,from,toward,seconds)}
    fn traverse_robot_with_frost(&self,id:RobotId,kind:RobotKind,from:DVec3,toward:DVec3,seconds:f64,frost:&FrostSurface)->Option<DVec3>{self.inner.traverse_robot_with_frost(id,kind,from,toward,seconds,frost)}
    fn robot_heat_contact(&self,id:RobotId,kind:RobotKind,from:DVec3,reached:DVec3,frost:&FrostSurface)->Option<DVec3>{self.inner.robot_heat_contact(id,kind,from,reached,frost)}
    fn observe_ground(&mut self,read:&ExternalGroundRead<'_>)->Result<(),String>{self.inner.observe_ground(read)}
}
