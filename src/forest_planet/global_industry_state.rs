//! E268 optional single-host industry owner surface and bounded checkpoint
//! chunk. Wire this into E249's actual authority, not a second local sim.
//! No save file, alternate wallet, frost ownership or old-save migration.
use crate::{
    global_automation::{AutomationSnapshot, GlobalAutomation, JobId, Robot, RobotId, RobotKind,
        RobotQuote, RobotSettings, RobotPowerTerms, WorkIntent, WorkPermit, MAX_ROUTE_CELLS, MAX_ROBOTS},
    global_supply::{BuildKind,BuildLinks,BuildQuote, Building, BuildingId, ConsumerId, GasFieldId,
        GlobalSupply,OrderId,ServiceNeed,ServiceRequest,SupplySettings,SupplySnapshot,MAX_TICK_S,
        ConsumedServiceGrant,InstalledServiceGrant,PowerDeliveryRead,StoragePowerSnapshot,GeneratorDeliveryRead,
        gas_generator::FrozenGasGeneratorTerms,generator_power::GeneratorPowerSnapshot},
    replica::WorldIdentity,
    global_save_adapter::{GlobalSaveProfile,planet_size::PlanetSizeProfile},
    save::ForestWorldIdentity,
    thaw::{FINE_FACE_RESOLUTION, FrostCell, FrostSurface, ThawDelta},
};
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, collections::{BTreeMap, BTreeSet}};

// New read-only bounded network candidate nested here so historical
// module declarations and the original checkpoint bytes remain unchanged.
#[path="global_industry_view.rs"]
mod industry_view;
pub(crate) use industry_view::{IndustryView,IndustryViewTerms,IndustryBuildingRead,IndustryFieldRead,IndustryRobotRead,
    IndustryStructuralRead,IndustryBuildingPlacement,MAX_INDUSTRY_VIEW_BYTES};
pub const INDUSTRY_SCHEMA: u16 = 1;
const GENERATOR_INDUSTRY_SCHEMA:u16=2;
const ROBOT_POWER_IDENTITY_SCHEMA:u16=3;
// Selected actual original source must also be verified by the outer profile
// and native geometry. The immutable asset record is not an import proof.
pub(crate) const GAS_GENERATOR_MODEL_PATH:&str="models/supply/gasgenerator.glb";
pub(crate) const GAS_GENERATOR_MODEL_BYTES:u64=354184;
pub(crate) const GAS_GENERATOR_MODEL_GIT_BLOB:&str="4d8b6525841088c7a97a086918f7ccc2dc4b0251";
// Bound even the largest 64 x 2048 route/remaining arrays, building records
// and nested snapshots. The outer checkpoint also owns length and checksum.
pub const MAX_INDUSTRY_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct IndustrySettings {
    pub supply: SupplySettings,
    pub robots: RobotSettings,
    generator:Option<FrozenGasGeneratorTerms>,
    robot_power:Option<RobotPowerTerms>,
}
impl IndustrySettings {
    pub fn frozen_identity_bytes(&self) -> Result<Vec<u8>, String> {
        if let Some(terms)=self.robot_power{
            terms.validate()?;
            let generator=self.generator.map(|g|g.frozen_identity_bytes()).transpose()?;
            postcard::to_stdvec(&(ROBOT_POWER_IDENTITY_SCHEMA,&self.supply,&self.robots,terms,
                generator.map(|bytes|(bytes,GAS_GENERATOR_MODEL_PATH,GAS_GENERATOR_MODEL_BYTES,GAS_GENERATOR_MODEL_GIT_BLOB))))
                .map_err(|e|e.to_string())
        }else if let Some(generator)=self.generator{
            postcard::to_stdvec(&(GENERATOR_INDUSTRY_SCHEMA,&self.supply,&self.robots,generator.frozen_identity_bytes()?,
                GAS_GENERATOR_MODEL_PATH,GAS_GENERATOR_MODEL_BYTES,GAS_GENERATOR_MODEL_GIT_BLOB)).map_err(|e|e.to_string())
        }else{
            // Exactly the historical immutable tuple, not Option::None bytes.
            postcard::to_stdvec(&(INDUSTRY_SCHEMA,&self.supply,&self.robots)).map_err(|e|e.to_string())
        }
    }
    pub fn from_toml(source: &str) -> Result<Self, String> {
        Ok(Self {
            supply: SupplySettings::from_toml(source)?,
            robots: RobotSettings::from_toml(source)?,generator:None,robot_power:None,
        })
    }
    /// Only an explicit selected outer profile may call this, after actual
    /// original asset/root proof. No environment/file-discovery default.
    pub(crate) fn with_generator_terms(mut self,terms:FrozenGasGeneratorTerms)->Result<Self,String>{
        if self.generator.is_some(){return Err("generator profile already selected".into());}
        terms.frozen_identity_bytes()?;self.generator=Some(terms);Ok(self)
    }
    pub(crate) fn generator_terms(&self)->Option<FrozenGasGeneratorTerms>{self.generator}
    /// Select only on a fresh explicitly versioned outer world/slot. A TOML
    /// table alone never powers an old save or testfield profile.
    pub(crate) fn with_robot_power_terms(mut self,terms:RobotPowerTerms)->Result<Self,String>{
        if self.robot_power.is_some(){return Err("robot power profile already selected".into());}
        terms.validate()?;self.robot_power=Some(terms);Ok(self)
    }
    pub(crate) fn robot_power_enabled(&self)->bool{self.robot_power.is_some()}
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum IndustryItem {
    Building { id: BuildingId, kind: BuildKind },
    Robot { id: RobotId, kind: RobotKind },
}
#[derive(Clone, Copy, Debug)]
pub struct PaidIndustryOrder {
    pub order: OrderId,
    pub item: IndustryItem,
    pub euros: f64,
}

/// One already checked canonical industry quote. Only IndustryState creates
/// this token inside the validated purchase callback, not a guest payload.
pub struct IndustryDebitQuote(WorldIdentity, Vec<u8>, PaidIndustryOrder);
impl IndustryDebitQuote {
    pub fn consume(self) -> (WorldIdentity, Vec<u8>, PaidIndustryOrder) { (self.0,self.1,self.2) }
}

/// Implement with the same actual E249 authority that owns frost, economy,
/// story and authenticated orders. The trait must never mint extra income or
/// use a guest's unverified position. The industry module does not construct
/// any of these proofs from a local substitute economy.
pub trait IndustryAuthority {
    fn world_identity(&self) -> WorldIdentity;
    fn forest_identity(&self) -> &ForestWorldIdentity;
    /// Exact profile of the already validated owner/restore context.
    /// Existing detached legacy fixtures without this reader remain fine-raster
    /// only. A selected E289 source must return the actual immutable profile,
    /// never infer it from radius or trust an arbitrary FrostSurface alone.
    fn frozen_world_profile(&self)->Option<&GlobalSaveProfile>{None}
    /// Outer validated checkpoint/source frontier, not a render frame count.
    fn confirmed_frontier(&self) -> u64;
    fn frost(&self) -> &FrostSurface;
    fn actor_ground(&self, player: u8) -> Option<DVec3>;
    fn verified_field(&self, id: GasFieldId, ground: DVec3) -> bool;
    fn verified_build(&self, ground: DVec3, kind: BuildKind, link: Option<DVec3>) -> bool;
    /// Ground/scene witness for a previously accepted restored building.
    fn verified_restored_build(&self, building: &Building, link: Option<DVec3>) -> bool;
    // Legacy witness cannot silently drop a generator connection. The real
    // selected scene/outer owner implements both-link proof explicitly.
    fn verified_build_links(&self,ground:DVec3,kind:BuildKind,links:BuildLinks,_rows:&BTreeMap<BuildingId,Building>)->bool{
        links.legacy().is_some_and(|link|self.verified_build(ground,kind,link))
    }
    fn verified_restored_build_links(&self,building:&Building,links:BuildLinks,_prior:&BTreeMap<BuildingId,Building>)->bool{
        links.legacy().is_some_and(|link|self.verified_restored_build(building,link))
    }
    fn verified_robot_ground(&self, id: Option<RobotId>, kind: RobotKind, ground: DVec3) -> bool;
    /// Current authenticated actor's real robot purchase/station-reach policy.
    fn authorized_robot_purchase(&self, player: u8, kind: RobotKind, ground: DVec3) -> bool;
    fn authorize_robot_control(&self, player: u8, id: RobotId) -> bool;
    fn verified_job_route(&self, player: u8, id: RobotId, route: &[FrostCell]) -> bool;

    /// Existing host purchase/OrderId owner. Ok means the exact real receipt
    /// was committed once; Err must not represent an uncertain partial debit.
    fn debit_industry_once(&mut self, quote: IndustryDebitQuote) -> Result<(), String>;
    /// Read-only canonical paid-order proof, including exact item and price.
    /// On restore this comes from the same validated outer ledger, never from
    /// the industry snapshot's own claim or a replay of a purchase.
    fn confirmed_industry_order(&self, order: PaidIndustryOrder) -> bool;
    /// Count of ALL canonical accepted E268 purchases (not other categories).
    /// Together with exact unique row proofs, this denies omitted purchases.
    fn confirmed_industry_order_count(&self) -> usize;
    /// Real current shortages/consumer anchors, not arbitrary client demands.
    fn service_requests(&self, tick: u64, dt_s: f64) -> Result<Vec<ServiceRequest>, String>;
    /// Install a single actual source-backed transfer in its consumer.
    fn apply_service(
        &mut self, tick: u64, consumer: ConsumerId, delivered: ServiceNeed,
    ) -> Result<(), String>;
    /// New explicit storage profile requires an actual typed consumer.
    /// No legacy tuple, arbitrary external-energy setter or fallback sink.
    fn apply_service_grant(&mut self,_grant:ConsumedServiceGrant)->Result<InstalledServiceGrant,String>{
        Err("actual storage vehicle consumer unavailable".into())
    }
    /// Actual permits after service transfers; no generic kWh-to-m² rule.
    fn work_permits(
        &self, tick: u64, dt_s: f64, robots: &BTreeMap<RobotId, Robot>,
    ) -> Result<Vec<WorkPermit>, String>;
    fn traverse_robot(
        &self, id: RobotId, kind: RobotKind, from: DVec3, toward: DVec3, seconds: f64,
    ) -> Option<DVec3>;
    fn robot_heat_contact(&self,_id:RobotId,_kind:RobotKind,from:DVec3,reached:DVec3,frost:&FrostSurface)->Option<DVec3>{
        crate::global_automation::default_work_contact(from,reached,frost)
    }
    /// The *sole* canonical frost/area/wallet/story operation. Return its
    /// real confirmed delta; never apply a second pulse on receiving it.
    fn apply_robot_work(&mut self, intent: &WorkIntent) -> Result<ThawDelta, String>;
}

#[derive(Serialize, Deserialize)]
struct IndustrySnapshot {
    schema: u16,
    world: WorldIdentity,
    forest: ForestWorldIdentity,
    source_frontier: u64,
    order_frontier: [Option<u32>; 2],
    last_tick: Option<u64>,
    supply: SupplySnapshot,
    robots: AutomationSnapshot,
}

pub struct IndustryFrame {
    pub generator_flow:Vec<GeneratorDeliveryRead>,
    pub gas_flow: BTreeSet<BuildingId>,
    pub solar_flow: BTreeSet<BuildingId>,
    pub storage_flow:BTreeSet<BuildingId>,
    pub installed_power:Vec<PowerDeliveryRead>,
    pub receipts:Vec<ThawDelta>,
}

/// One optional member of the authoritative Session state. No mutable child
/// resource escape, no duplicate wallet, no generic external debit exception.
pub struct IndustryState {
    world: WorldIdentity,
    forest: ForestWorldIdentity,
    selected_size:Option<PlanetSizeProfile>,
    settings: IndustrySettings,
    supply: GlobalSupply,
    robots: GlobalAutomation,
    order_frontier: [Option<u32>; 2],
    last_tick: Option<u64>,
    faulted: bool,
}
/// Bind exact selected geometry; a legacy owner is limited to the original
/// fine raster even when its radius differs. Admission does not hash/generate
/// a second world each tick: the outer owner already froze the real profile.
fn industry_geometry(owner:&impl IndustryAuthority,forest:&ForestWorldIdentity)->Result<Option<PlanetSizeProfile>,String>{
    let frost=owner.frost();
    if frost.radius_m().to_bits()!=forest.radius_m.to_bits(){return Err("foreign industry Frost radius".into());}
    match owner.frozen_world_profile(){
        Some(profile) if profile.identity()==forest&&profile.matches_frost_geometry(frost)=>Ok(profile.selected_size()),
        None if frost.face_resolution()==FINE_FACE_RESOLUTION=>Ok(None),
        _=>Err("foreign industry Frost raster or selected world profile".into()),
    }
}
impl IndustryState {
    pub fn new(settings: IndustrySettings, owner: &impl IndustryAuthority) -> Result<Self, String> {
        if owner.confirmed_industry_order_count()!=0 {
            return Err("fresh industry requires empty canonical industry ledger".into());
        }
        Self::new_detached(settings,owner)
    }
    fn new_detached(settings: IndustrySettings, owner: &impl IndustryAuthority) -> Result<Self, String> {
        let world = owner.world_identity();
        let forest = owner.forest_identity().clone();
        forest.validate()?;
        let frost = owner.frost();
        if world.epoch == 0 || world.profile == 0 {
            return Err("industry requires actual ForestSurfaceV1 world/profile identity".into());
        }
        let selected_size=industry_geometry(owner,&forest)?;
        Ok(Self {
            world, forest,selected_size,
            settings: settings.clone(),
            supply: GlobalSupply::new_with_generator(settings.supply,frost.radius_m(),settings.generator)?,
            robots: GlobalAutomation::new(settings.robots, frost)?,
            order_frontier: [None; 2], last_tick: None, faulted: false,
        })
    }
    fn check_owner(&self, owner: &impl IndustryAuthority) -> Result<(), String> {
        if self.faulted || self.robots.faulted() || self.world != owner.world_identity()
            || &self.forest != owner.forest_identity()
            || industry_geometry(owner,&self.forest).ok()!=Some(self.selected_size)
        {
            return Err("foreign or faulted industry authority".into());
        }
        Ok(())
    }
    pub fn frozen_identity_bytes(&self)->Result<Vec<u8>,String> { self.settings.frozen_identity_bytes() }
    pub fn supply(&self) -> &GlobalSupply { &self.supply }
    pub(crate) fn generator_enabled(&self)->bool{self.supply.generator_enabled()}
    pub(crate) fn generator_terms(&self)->Option<FrozenGasGeneratorTerms>{self.settings.generator_terms()}
    pub(crate) fn robot_power_enabled(&self)->bool{self.settings.robot_power_enabled()}
    pub(crate) fn enable_storage_power(&mut self)->Result<(),String>{
        if self.robot_power_enabled(){self.supply.enable_robot_power()}else{self.supply.enable_storage_power()}
    }
    fn validate_robot_power_rows(&self,snap:&StoragePowerSnapshot)->Result<(),String>{
        if self.robot_power_enabled()!=snap.robot_only(){return Err("foreign selected robot power snapshot".into());}
        if let Some(terms)=self.settings.robot_power{
            for (id,energy,count) in snap.robot_rows(){
                let robot=self.robots.robots().get(&RobotId(id)).ok_or("robot power receipt missing actual paid robot")?;
                let max=terms.kwh(robot.kind,MAX_TICK_S)*count as f64;
                let eps=4.*(count as f64+64.)*f64::EPSILON;
                if !energy.is_finite()||energy<=0.||!max.is_finite()||eps>=1e-4||energy-max>max*eps{
                    return Err("robot power receipt exceeds frozen operating demand".into());
                }
            }
        }
        Ok(())
    }
    pub(crate) fn restore_storage_power(&mut self,snap:StoragePowerSnapshot)->Result<(),String>{
        self.validate_robot_power_rows(&snap)?;
        if self.robot_power_enabled(){self.supply.restore_robot_power(snap)}else{self.supply.restore_storage_power(snap)}
    }
    pub(crate) fn storage_power_evidence(&self)->Option<&StoragePowerSnapshot>{self.supply.storage_power_evidence()}
    pub(crate) fn storage_power_snapshot(&self)->Result<Option<StoragePowerSnapshot>,String>{
        let snap=self.supply.storage_power_snapshot()?;
        if let Some(s)=snap.as_ref(){self.validate_robot_power_rows(s)?;}
        else if self.robot_power_enabled(){return Err("selected robot power proof missing".into());}
        Ok(snap)
    }
    pub fn robots(&self) -> &GlobalAutomation { &self.robots }
    pub fn last_tick(&self) -> Option<u64> { self.last_tick }
    pub(crate) fn checkpoint_order_frontier(&self)->[Option<u32>;2] {self.order_frontier}
    pub fn faulted(&self) -> bool { self.faulted || self.robots.faulted() }
    fn check_order(&self, order: OrderId) -> Result<(), String> {
        let i = usize::from(order.player);
        if i >= self.order_frontier.len() || order.seq == 0
            || self.order_frontier[i].is_some_and(|seq| order.seq <= seq)
        {
            return Err("duplicate or stale industry order".into());
        }
        Ok(())
    }
    pub fn reveal_field(
        &mut self, owner: &impl IndustryAuthority, id: GasFieldId, ground: DVec3,
    ) -> Result<(), String> {
        self.check_owner(owner)?;
        if !owner.verified_field(id,ground) { return Err("gas field not confirmed by host".into()); }
        self.supply.reveal_confirmed(id,ground)
    }
    pub fn quote_build(
        &self, owner: &impl IndustryAuthority, player: u8, ground: DVec3, kind: BuildKind,
    ) -> Result<BuildQuote, String> {
        self.check_owner(owner)?;
        let actor = owner.actor_ground(player).ok_or("missing authenticated builder position")?;
        self.supply.quote_links(actor,ground,kind,|p,k,l,rows| owner.verified_build_links(p,k,l,rows))
    }
    pub fn buy_building<A: IndustryAuthority>(
        &mut self, owner: &mut A, quote: BuildQuote, order: OrderId,
    ) -> Result<BuildingId, String> {
        self.check_owner(owner)?;
        self.check_order(order)?;
        self.validate_orders(owner)?;
        let actor = owner.actor_ground(order.player).ok_or("missing authenticated builder position")?;
        let item = IndustryItem::Building { id: quote.building().id, kind: quote.building().kind };
        // The child validates placement first and invokes debit only after all
        // fallible local checks. Sequential borrows of the same host only.
        let world=self.world;
        let frozen=self.frozen_identity_bytes()?;
        let owner = RefCell::new(owner);
        let id = self.supply.confirm_purchase_links(
            quote,order,actor,
            |p,k,l,rows| owner.borrow().verified_build_links(p,k,l,rows),
            |order,euros| owner.borrow_mut().debit_industry_once(IndustryDebitQuote(world,frozen,PaidIndustryOrder { order,item,euros })),
        )?;
        self.order_frontier[usize::from(order.player)] = Some(order.seq);
        if let Err(error)=self.validate_orders(&**owner.borrow()) {
            self.faulted=true;
            return Err(error);
        }
        Ok(id)
    }
    /// Read-only matching local station/spawn and frozen automation terms.
    /// The actual buy command still consumes an admission and rechecks them.
    pub(crate) fn quote_robot(&self,owner:&impl IndustryAuthority,player:u8,kind:RobotKind,ground:DVec3)
        ->Result<RobotQuote,String> {
        self.check_owner(owner)?;self.validate_orders(owner)?;
        if owner.actor_ground(player).is_none()||!owner.authorized_robot_purchase(player,kind,ground){
            return Err("robot purchase/station access not authorized".into());
        }
        self.robots.quote_robot(kind,ground,|p,k|owner.verified_robot_ground(None,k,p))
    }
    pub fn buy_robot<A: IndustryAuthority>(
        &mut self, owner: &mut A, kind: RobotKind, ground: DVec3, order: OrderId,
    ) -> Result<RobotId, String> {
        self.check_owner(owner)?;
        self.check_order(order)?;
        self.validate_orders(owner)?;
        // The actual host's purchase and spawn policy must also verify current
        // station access/actor reach; no remote unsigned automated purchase.
        if owner.actor_ground(order.player).is_none()
            || !owner.authorized_robot_purchase(order.player,kind,ground)
        {
            return Err("robot purchase/station access not authorized".into());
        }
        let item = IndustryItem::Robot { id: self.robots.next_robot_id(), kind };
        let world=self.world;
        let frozen=self.frozen_identity_bytes()?;
        let owner = RefCell::new(owner);
        let id = self.robots.buy_robot(
            kind,ground,order,
            |p,k| owner.borrow().verified_robot_ground(None,k,p),
            |order,euros| owner.borrow_mut().debit_industry_once(IndustryDebitQuote(world,frozen,PaidIndustryOrder { order,item,euros })),
        )?;
        self.order_frontier[usize::from(order.player)] = Some(order.seq);
        if let Err(error)=self.validate_orders(&**owner.borrow()) {
            self.faulted=true;
            return Err(error);
        }
        Ok(id)
    }
    pub fn assign_robot(
        &mut self, owner: &impl IndustryAuthority, player: u8, id: RobotId, route: Vec<FrostCell>,
    ) -> Result<JobId, String> {
        self.check_owner(owner)?;
        if !(2..=MAX_ROUTE_CELLS).contains(&route.len())
            || !owner.authorize_robot_control(player,id) || !owner.verified_job_route(player,id,&route)
        {
            return Err("robot job not authorized by host".into());
        }
        self.robots.assign(id,owner.frost(),route)
    }
    pub fn pause_robot(
        &mut self, owner: &impl IndustryAuthority, player: u8, id: RobotId, paused: bool,
    ) -> Result<(), String> {
        self.check_owner(owner)?;
        if !owner.authorize_robot_control(player,id) { return Err("robot control denied".into()); }
        self.robots.pause(id,paused)
    }
    pub fn cancel_robot(
        &mut self, owner: &impl IndustryAuthority, player: u8, id: RobotId,
    ) -> Result<(), String> {
        self.check_owner(owner)?;
        if !owner.authorize_robot_control(player,id) { return Err("robot control denied".into()); }
        self.robots.cancel(id)
    }

    /// The outer Session calls this once, at the same authority tick as actual
    /// receipts and consumer updates. Fail closed if uncertainty arises after
    /// any accepted transfer/heat; no replay, rollback, or later save.
    pub fn tick(
        &mut self, owner: &mut impl IndustryAuthority, tick: u64, dt_s: f64, sunlight: f64,
    ) -> Result<IndustryFrame, String> {
        self.tick_with_route_factor(owner,tick,dt_s,sunlight,1.0)
    }
    pub(crate) fn validate_route_factor(&self,factor:f64)->Result<(),String>{self.robots.validate_route_factor(factor)}
    /// Existing host tick with an independently validated actual purchased
    /// Robotics non-work relocation factor. No new energy, heat or timer.
    pub(crate) fn tick_with_route_factor(
        &mut self,owner:&mut impl IndustryAuthority,tick:u64,dt_s:f64,sunlight:f64,route_factor:f64,
    )->Result<IndustryFrame,String>{
        if !sunlight.is_finite()||!(0.0..=1.0).contains(&sunlight){return Err("invalid sunlight".into());}
        self.tick_with_local_sunlight(owner,tick,dt_s,route_factor,|_|Ok(sunlight))
    }
    pub(crate) fn tick_with_local_sunlight(
        &mut self,owner:&mut impl IndustryAuthority,tick:u64,dt_s:f64,route_factor:f64,
        sunlight:impl FnMut(&Building)->Result<f64,String>,
    )->Result<IndustryFrame,String>{
        self.tick_with_local_sunlight_and_robot_efficiency(owner,tick,dt_s,route_factor,1.,sunlight)
    }
    /// Existing paid Engineering rank now improves the actual robot-only
    /// operating kWh rate in E288, never a removed player battery or heat
    /// budget. Rank zero and all historical profiles keep their exact feed.
    pub(crate) fn validate_robot_efficiency(&self,factor:f64)->Result<(),String>{
        match self.settings.robot_power{
            Some(terms)=>terms.validate_efficiency(factor),
            None if factor==1.=>Ok(()),
            None=>Err("robot efficiency requires selected robot-only power".into()),
        }
    }
    pub(crate) fn tick_with_local_sunlight_and_robot_efficiency(
        &mut self,owner:&mut impl IndustryAuthority,tick:u64,dt_s:f64,route_factor:f64,
        robot_efficiency:f64,sunlight:impl FnMut(&Building)->Result<f64,String>,
    )->Result<IndustryFrame,String>{
        self.check_owner(owner)?;
        self.validate_route_factor(route_factor)?;
        self.validate_robot_efficiency(robot_efficiency)?;
        if !dt_s.is_finite() || !(0.0..=MAX_TICK_S).contains(&dt_s)
            || self.last_tick.is_some_and(|last| tick <= last)
            || self.last_tick != self.supply.last_tick()
            || self.last_tick != self.robots.last_tick()
        {
            return Err("replayed or mixed industry tick frontier".into());
        }
        // E288: use the *actual* scene-tested permits once as an upper
        // bound, then fund those same paid robots, not a second list of
        // arbitrary UI power requests. The existing scene also prepares
        // the authoritative traverse/contact witnesses inside this call.
        let robot_coverage=if self.settings.robot_power.is_some(){
            Some(self.supply.robot_power_coverage().ok_or("selected robot operating power requires actual paid storage topology")?)
        }else{None};
        let mut robot_plan=if let Some(terms)=self.settings.robot_power{
            let coverage=robot_coverage.as_ref().ok_or("missing actual robot storage coverage")?;
            let geometry=owner.work_permits(tick,dt_s,self.robots.robots())?;
            if geometry.len()>MAX_ROBOTS{return Err("too many robot geometry permits".into());}
            let mut seen=BTreeSet::new();
            let mut plan=BTreeMap::new();
            for permit in geometry{
                let robot=self.robots.robots().get(&permit.robot).ok_or("permit for unknown paid robot")?;
                if !permit.seconds.is_finite()||!(0.0..=dt_s).contains(&permit.seconds)||!seen.insert(permit.robot){
                    return Err("invalid or duplicate robot geometry permit".into());
                }
                let wanted=terms.kwh_with_efficiency(robot.kind,permit.seconds,robot_efficiency);
                if wanted>0.&&wanted.is_finite()&&robot.needs_operating_power(owner.frost())
                    &&coverage.covers(robot.ground)
                    &&robot.planned_direction(owner.frost(),self.robots.profile(robot.kind),permit.seconds,route_factor)
                        .is_some_and(|toward|coverage.covers_motion(robot.ground,toward)){
                    plan.insert(permit.robot,(robot.kind,permit.seconds,
                        ServiceRequest{consumer:ConsumerId::Robot(permit.robot.0),ground:robot.ground,need:ServiceNeed::PowerKwh(wanted)}));
                }
            }
            Some(plan)
        }else{None};
        let requests=if let Some(plan)=robot_plan.as_ref(){plan.values().map(|(_,_,request)|*request).collect()}
            else{owner.service_requests(tick,dt_s)?};
        let frame=self.supply.tick_with_local_sunlight(tick,dt_s,&requests,sunlight)?;
        // Supply has now changed: all subsequent errors fault this owner.
        let result = (|| {
            let mut installed_power=Vec::new();
            let mut funded_permits=Vec::new();
            for grant in frame.grants{
                if let (Some(terms),Some(plan))=(self.settings.robot_power,robot_plan.as_mut()){
                    let actual=self.supply.consume_power_grant(grant)?;
                    let ConsumerId::Robot(id)=actual.consumer() else{return Err("player fleet may not draw storage power".into());};
                    let (kind,seconds,_)=plan.remove(&RobotId(id)).ok_or("foreign/repeated robot operating grant")?;
                    let used=actual.delivered_kwh();
                    let funded=terms.seconds_with_efficiency(kind,used,seconds,robot_efficiency);
                    // The robot has no invisible accumulated battery. This
                    // power is consumed by this frame's operating attempt;
                    // any geometric block after the offer does not create
                    // credit for a future frame or a second thaw receipt.
                    let installed=actual.confirm_installed(used)?;
                    let confirmed=self.supply.confirm_power_install(installed)?;
                    installed_power.push(confirmed);
                    if funded>0.{funded_permits.push(WorkPermit{robot:RobotId(id),seconds:funded});}
                }else if self.supply.storage_power_enabled(){
                    let actual=self.supply.consume_power_grant(grant)?;
                    let installed=owner.apply_service_grant(actual)?;
                    let confirmed=self.supply.confirm_power_install(installed)?;
                    if confirmed.installed_kwh>0.{installed_power.push(confirmed);}
                }else{
                    let (t,consumer,delivered)=self.supply.consume_grant(grant)?;
                    owner.apply_service(t,consumer,delivered)?;
                }
            }
            let permits=if robot_plan.is_some(){funded_permits}else{owner.work_permits(tick,dt_s,self.robots.robots())?};
            let intents=self.robots.advance_with_contact(
                tick,dt_s,owner.frost(),&permits,route_factor,
                |id,kind,from,toward,seconds|{
                    if robot_coverage.as_ref().is_some_and(|c|!c.covers_motion(from,toward)){return None;}
                    owner.traverse_robot(id,kind,from,toward,seconds)
                },
                |id,kind,from,reached,frost|owner.robot_heat_contact(id,kind,from,reached,frost),
            )?;
            let mut receipts = Vec::new();
            for intent in intents {
                receipts.push(self.robots.dispatch_once(intent,|work| owner.apply_robot_work(work))?);
            }
            Ok(IndustryFrame {
                gas_flow: frame.gas_flow, solar_flow: frame.solar_flow,generator_flow:frame.generator_flow,
                storage_flow:frame.storage_flow,installed_power,receipts,
            })
        })();
        if result.is_err() { self.faulted = true; }
        else { self.last_tick = Some(tick); }
        result
    }

    /// Same exact typed rows without allocating and sorting on every Host
    /// publication. Iterating buildings before robots is suitable for the
    /// uniqueness/frontier proof only, never the canonical ordered save read.
    fn iter_paid_orders(&self) -> impl Iterator<Item=PaidIndustryOrder> + '_ {
        self.supply.paid_rows().map(|(b,p)| PaidIndustryOrder {
            order: p.order, item: IndustryItem::Building { id: b.id, kind: b.kind }, euros: p.euros,
        }).chain(self.robots.paid_rows().map(|(r,p)| PaidIndustryOrder {
            order: p.order, item: IndustryItem::Robot { id: r.id, kind: r.kind }, euros: p.euros,
        }))
    }
    /// Exact persisted paid-order list for the shared typed wallet/ledger
    /// validator. It is not a request to debit these purchases again.
    pub fn paid_orders(&self) -> Vec<PaidIndustryOrder> {
        let mut rows: Vec<_> = self.iter_paid_orders().collect();
        rows.sort_by_key(|r| r.order);
        rows
    }
    fn validate_orders(&self, owner: &impl IndustryAuthority) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        let mut frontier: [Option<u32>; 2] = [None; 2];
        let expected_count=owner.confirmed_industry_order_count();
        for row in self.iter_paid_orders() {
            let i = usize::from(row.order.player);
            if i >= frontier.len() || row.order.seq == 0 || !seen.insert(row.order)
                || !row.euros.is_finite() || row.euros <= 0.0
                || !owner.confirmed_industry_order(row)
            {
                return Err("missing/duplicate canonical industry paid order".into());
            }
            frontier[i] = Some(frontier[i].unwrap_or(0).max(row.order.seq));
        }
        if seen.len() != expected_count {
            return Err("industry snapshot omits or adds canonical purchases".into());
        }
        if frontier != self.order_frontier { return Err("industry order frontier mismatch".into()); }
        Ok(())
    }

    /// Capture checks actual immutable discovered sites, authored placements,
    /// exact connected anchors and robot poses through the live FrostSurface
    /// witness selected by the outer authority. No trust in render residue.
    pub(crate) fn validate_checkpoint_geometry(&self,
        field:impl FnMut(GasFieldId,DVec3)->bool,
        mut building:impl FnMut(&Building,Option<DVec3>)->bool,
        robot:impl FnMut(RobotId,RobotKind,DVec3)->bool,
        topology:impl FnOnce(&[Building])->bool,
    )->Result<(),String>{
        self.validate_checkpoint_geometry_links(field,|b,l,_|l.legacy().is_some_and(|legacy|building(b,legacy)),robot,topology)
    }
    pub(crate) fn validate_checkpoint_geometry_links(&self,
        mut field:impl FnMut(GasFieldId,DVec3)->bool,mut building:impl FnMut(&Building,BuildLinks,&BTreeMap<BuildingId,Building>)->bool,
        mut robot:impl FnMut(RobotId,RobotKind,DVec3)->bool,topology:impl FnOnce(&[Building])->bool)->Result<(),String>{
        for (&id,&ground) in self.supply.revealed_fields(){
            if !field(id,ground){return Err("actual revealed field frost/scene checkpoint witness unavailable".into());}
        }
        let buildings=self.supply.buildings();
        for b in buildings.values(){
            let link=self.supply.resolved_build_links(b.kind)?;
            if !building(b,link,buildings){return Err("actual building footprint/link frost or scene checkpoint witness unavailable".into());}
        }
        for r in self.robots.robots().values(){
            if !robot(r.id,r.kind,r.ground){return Err("actual robot checkpoint pose witness unavailable".into());}
        }
        self.validate_checkpoint_topology(topology)
    }
    /// Detached restored candidates are not yet in the ECS/render scene.
    /// Independently verify the full sorted authored placement/link set;
    /// per-row terrain/spacing/scene checks alone cannot prove no overlap.
    pub(crate) fn validate_checkpoint_topology(&self,witness:impl FnOnce(&[Building])->bool)->Result<(),String>{
        let rows:Vec<_>=self.supply.buildings().values().cloned().collect();
        if !witness(&rows){return Err("actual candidate industry topology overlap/clearance witness unavailable".into());}
        Ok(())
    }

    /// Optional outer-checkpoint payload only. No pending grant, work intent,
    /// mixed tick, foreign world or unconfirmed expense is saveable.
    pub fn capture_chunk(&self, owner: &impl IndustryAuthority) -> Result<Vec<u8>, String> {
        self.check_owner(owner)?;
        self.validate_orders(owner)?;
        if self.last_tick != self.supply.last_tick() || self.last_tick != self.robots.last_tick() {
            return Err("mixed industry checkpoint tick frontier".into());
        }
        if self.robot_power_enabled(){self.storage_power_snapshot()?;}
        let generator=self.supply.generator_snapshot()?;
        if generator.is_some()!=self.settings.generator.is_some(){return Err("industry generator selection/evidence mismatch".into());}
        let snapshot = IndustrySnapshot {
            schema: if generator.is_some(){GENERATOR_INDUSTRY_SCHEMA}else{INDUSTRY_SCHEMA}, world: self.world, forest: self.forest.clone(),
            source_frontier: owner.confirmed_frontier(), order_frontier: self.order_frontier,
            last_tick: self.last_tick, supply: self.supply.snapshot()?, robots: self.robots.snapshot()?,
        };
        // Postcard tuple has no extra prefix; explicit schema2 adds a bounded
        // actual generator sidecar. Schema1 remains exactly the old struct.
        let bytes=(if let Some(proof)=generator{postcard::to_stdvec(&(snapshot,proof))}
            else{postcard::to_stdvec(&snapshot)}).map_err(|e|e.to_string())?;
        if bytes.len() > MAX_INDUSTRY_BYTES { return Err("industry chunk too large".into()); }
        Ok(bytes)
    }

    /// Both chunks have already passed complete detached restore. Keep the
    /// immutable supply discoveries and confirmed topology across overwrite;
    /// robot positions, jobs and energy stocks are real mutable state.
    pub(crate) fn validate_checkpoint_successor(old:&[u8],new:&[u8])->Result<(),String> {
        let (a,old_generator)=decode_industry_chunk(old)?;let (b,new_generator)=decode_industry_chunk(new)?;
        if a.world!=b.world||a.forest!=b.forest||a.source_frontier>b.source_frontier
            ||a.last_tick>b.last_tick||a.order_frontier.iter().zip(b.order_frontier).any(|(x,y)|*x>y)
        {return Err("industry checkpoint source/tick/order rollback".into());}
        a.supply.validate_successor(&b.supply)?;
        match (old_generator,new_generator){
            (None,None)=>Ok(()),
            (Some(old),Some(new))=>old.validate_successor(&new,a.last_tick.unwrap_or(0)),
            _=>Err("industry generator schema changed".into()),
        }
    }

    /// Detached reconstruction against the already validated *same* outer
    /// world, frost, frozen settings, source frontier and actual paid ledger.
    /// Install this state together with the other checkpoint components only
    /// after every outer validation succeeds. Never synthesize a legacy chunk.
    pub fn restore_chunk(
        bytes: &[u8], settings: &IndustrySettings, owner: &impl IndustryAuthority,
    ) -> Result<Self, String> {
        let (snap,proof)=decode_industry_chunk(bytes)?;
        let generator=match (settings.generator,proof){
            (None,None)=>None,(Some(terms),Some(proof))=>Some((terms,proof)),
            _=>return Err("industry generator schema differs from explicit selected profile".into()),
        };
        // Validate the actual expected WorldIdentity and ForestWorldIdentity,
        // not just two frost masks with the same resolution and radius.
        let mut state = Self::new_detached(settings.clone(),owner)?;
        if snap.world != state.world || snap.forest != state.forest
            || postcard::to_stdvec(&snap.forest).map_err(|e| e.to_string())?
                != postcard::to_stdvec(&state.forest).map_err(|e| e.to_string())?
            || snap.source_frontier != owner.confirmed_frontier()
        {
            return Err("foreign or stale industry checkpoint".into());
        }
        state.supply = GlobalSupply::restore_snapshot_links(
            snap.supply,&settings.supply,state.forest.radius_m,generator,
            |field,p| owner.verified_field(field,p),
            |b,link,prior| owner.verified_restored_build_links(b,link,prior),
        )?;
        state.robots = GlobalAutomation::restore_snapshot(
            snap.robots,&settings.robots,owner.frost(),
            |id,k,p| owner.verified_robot_ground(Some(id),k,p),
        )?;
        state.order_frontier = snap.order_frontier;
        state.last_tick = snap.last_tick;
        if state.last_tick != state.supply.last_tick() || state.last_tick != state.robots.last_tick() {
            return Err("mixed restored industry tick frontier".into());
        }
        state.validate_orders(owner)?;
        Ok(state)
    }
}

fn decode_industry_chunk(bytes:&[u8])->Result<(IndustrySnapshot,Option<GeneratorPowerSnapshot>),String>{
    if bytes.is_empty()||bytes.len()>MAX_INDUSTRY_BYTES{return Err("empty or oversized industry checkpoint chunk".into());}
    let (snap,rest)=postcard::take_from_bytes::<IndustrySnapshot>(bytes).map_err(|e|e.to_string())?;
    match snap.schema{
        INDUSTRY_SCHEMA if rest.is_empty()=>Ok((snap,None)),
        GENERATOR_INDUSTRY_SCHEMA=>{
            let (proof,remaining)=postcard::take_from_bytes::<GeneratorPowerSnapshot>(rest).map_err(|e|e.to_string())?;
            if !remaining.is_empty(){return Err("invalid generator industry trailing bytes".into());}Ok((snap,Some(proof)))
        },_=>Err("invalid industry schema/trailing bytes".into()),
    }
}
