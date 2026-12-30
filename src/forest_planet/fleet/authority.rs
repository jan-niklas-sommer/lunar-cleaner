//! E267: local, non-wire fleet authority seam. The fleet still owns its
//! one physical vehicle and paid pulse queue, not a second world ledger.
use super::*;
use crate::global_object_frost::{GroundWitness, ObjectMarkResult};
use crate::native_owner_trees::{OwnerTreeFootRead,OwnerTreeVehicleSweep};
use crate::replica::WorldIdentity;
use bevy::ecs::system::SystemParam;

/// The exact, already-consumed fleet pulse's checked ground footprint.
/// Constructed only within fleet dispatch after first-contact resolution.
/// Neither this nor a raw aim point is a remote purchase/heat command.
#[derive(Debug)]
pub(crate) struct GroundDisc {
    pub(in crate::fleet) direction: DVec3,
    pub(in crate::fleet) radius_m: f64,
    pub(in crate::fleet) budget_m2: f64,
}

impl GroundDisc {
    pub fn direction(&self) -> DVec3 { self.direction }
    pub fn radius_m(&self) -> f64 { self.radius_m }
    pub fn budget_m2(&self) -> f64 { self.budget_m2 }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum GarageSpendKind {
    Purchase,
    Charge { delivered_kwh: f64, elapsed_s: f64 },
}
/// Local checkout only: constructed after tier/dependency, current battery,
/// station and balance checks. The real owner can revalidate these quantities
/// against its frozen catalog and the supplied pre-debit authoritative garage.
#[derive(Debug)]
pub(crate) struct GarageSpend {
    pub(in crate::fleet) tier: usize,
    pub(in crate::fleet) kind: GarageSpendKind,
    pub(in crate::fleet) cost: f64,
}
impl GarageSpend {
    pub fn tier(&self) -> usize { self.tier }
    pub fn kind(&self) -> GarageSpendKind { self.kind }
    pub fn cost(&self) -> f64 { self.cost }
    /// Reject mismatched profiles/ownership/battery before any debit. This
    /// is not a wire command nor a replacement for the owner's wallet check.
    pub fn validate(&self, profiles: &FleetProfiles, garage: &Garage,
        balance: f64) -> Result<(), String> {
        self.validate_researched(profiles,garage,balance,FleetResearchFactors::default())
    }
    pub fn validate_researched(&self,profiles:&FleetProfiles,garage:&Garage,balance:f64,
        research:FleetResearchFactors)->Result<(),String>{
        let p = profiles.tiers.get(self.tier).ok_or("Fahrzeug unbekannt")?;
        let i = self.tier;
        garage.validated_researched_ledger(profiles,research)?;
        let rounding = 64. * f64::EPSILON * self.cost.max(balance).max(1.);
        if !self.cost.is_finite() || self.cost <= 0. || !balance.is_finite()
            || balance < 0. || self.cost > balance + rounding {
            return Err("Ungültiger Fahrzeug-Kaufbetrag".into());
        }
        match self.kind {
            GarageSpendKind::Purchase if !garage.owned[i]
                && (i == 0 || garage.owned[i-1])
                && self.cost.to_bits() == p.price.to_bits() => Ok(()),
            GarageSpendKind::Charge { delivered_kwh, elapsed_s }
                if !profiles.energy_free_players() && garage.owned[i] && elapsed_s.is_finite() && elapsed_s > 0.
                && delivered_kwh.is_finite() && delivered_kwh > 0. => {
                    let need = (research.capacity_kwh(p) - garage.battery[i]).max(0.);
                    let expected = (p.charge_kw * elapsed_s / 3600.).min(need)
                        .min(balance / p.price_per_kwh);
                    if delivered_kwh.to_bits() == expected.to_bits()
                        && self.cost.to_bits() == (delivered_kwh * p.price_per_kwh).to_bits() {
                        Ok(())
                    } else { Err("Ungültiger Fahrzeug-Ladebetrag".into()) }
                }
            _ => Err("Ungültige Fahrzeug-Kauf- oder Ladeanforderung".into()),
        }
    }
}

/// Read-only canonical paid solid rows. Native implementations use already
/// accepted original machine/robot geometry (including loading rows), not
/// a heater width, scene heat tag or second collision state.
pub(crate) trait FleetPaidRead {
    fn blocks_body(&self,point:DVec3,horizontal_radius:f64,vertical_half:f64)->bool;
    fn blocks_foot(&self,foot:DVec3,height_m:f64)->bool{
        let Some(up)=foot.try_normalize()else{return true;};
        if !height_m.is_finite()||height_m<=0.{return true;}
        self.blocks_body(foot+up*height_m*0.5,0.30,height_m*0.5)
    }
}
/// Read-only same-current-world native HD geometry. The actual adapter owns
/// the verified prior scene stamp and one bounded local query budget; this
/// interface cannot move a body, submit heat or spend the wallet.
pub(crate) trait FleetWoodRead {
    /// Actual original measured model/dependencies available. Native HD
    /// cannot reserve a seat/debit using a not-yet-loaded or replaced rig.
    /// Old adapters cannot synthesize readiness by omission.
    fn vehicle_ready(&self,_tier:usize)->bool{false}
    fn sweep_hull(&self,hull:&OwnerTreeVehicleSweep)->OwnerTreeFootRead;
    /// A new/teleported chassis has no collision-clear continuous predecessor.
    /// Its actual original Base structural exterior must be positively proven
    /// in addition to the existing current full hull clearance. A missing
    /// selected adapter never invents exterior; normal warm motion does not
    /// use this stronger placement-only gate.
    fn cold_hull_ready(&self,_hull:&OwnerTreeVehicleSweep)->bool{false}
    fn foot_at(&self,foot:DVec3,height_m:f64)->OwnerTreeFootRead;
}
/// Legacy circles are allowed ONLY on the historical unbound Fleet. A
/// selected HD owner with missing/mismatched read remains Unavailable, never
/// a fallback to circles or a fabricated positive clearance.
#[derive(Clone,Copy)]
pub(crate) enum FleetWoodMode<'a>{
    Legacy,
    Verified{world:WorldIdentity,read:&'a dyn FleetWoodRead},
    Unavailable,
}
impl FleetWoodMode<'_>{
    pub(crate) fn is_legacy(self)->bool{matches!(self,Self::Legacy)}
    pub(crate) fn is_available(self)->bool{!matches!(self,Self::Unavailable)}
    pub(crate) fn foot_at(self,foot:DVec3,height_m:f64)->OwnerTreeFootRead{
        match self {Self::Legacy=>OwnerTreeFootRead::Clear,Self::Verified{read,..}=>read.foot_at(foot,height_m),
            Self::Unavailable=>OwnerTreeFootRead::Unavailable}
    }
}

pub(super) fn resolve_wood_binding(expected:Option<WorldIdentity>,offered:FleetWoodMode<'_>)->FleetWoodMode<'_>{
    match (expected,offered){
        (None,FleetWoodMode::Legacy)=>FleetWoodMode::Legacy,
        (Some(expected),FleetWoodMode::Verified{world,read}) if world==expected=>FleetWoodMode::Verified{world,read},
        _=>FleetWoodMode::Unavailable,
    }
}

/// No mutable frost/economy/mark references may leave the authority.
/// Implementations must synchronously publish each successful before/delta
/// to the same receipt/area/story/history chain before returning, not queue
/// arbitrary geometry or replay it after another outlet changes a tile.
pub(crate) trait FleetAuthority {
    /// Historical standalone route has no paid native industry/robot rows.
    fn paid_obstacles(&self)->Option<&dyn FleetPaidRead>{None}
    /// Legacy default is additionally checked against Fleet's immutable HD
    /// world binding. No missing native adapter can reopen selected HD work.
    fn wood_mode(&self)->FleetWoodMode<'_>{FleetWoodMode::Legacy}
    fn frost(&self) -> &FrostSurface;
    fn economy(&self) -> &ForestEconomy;
    fn object_marks(&self) -> &dyn ConfirmedObjectFrostRead;
    fn snow_ready(&self) -> bool;
    fn fatal_visual(&self) -> bool;
    fn shop_open(&self) -> bool;
    /// Existing actual canonical local foot state. A dry terrain sample
    /// under the actor is not permission to board while jumping/falling.
    fn foot_grounded(&self)->bool {false}
    fn replace_foot_runtime(&mut self, runtime: GlobalGameplayRuntime) -> Result<(), String>;
    /// Suppress any pending foot pulse while the vehicle owns the input.
    fn suppress_foot_contact(&mut self);
    /// Legacy owns the old cooldown; a unified adapter must leave time/cooldown
    /// to the single bridge tick, which still processes host transport/guest.
    fn tick_foot_held_off(&mut self, dt: f64);
    /// One actual unowned-tier purchase input after station verification. The
    /// extended owner records admission even if prerequisite/funds deny it.
    fn begin_vehicle_purchase(&mut self, _tier:usize)->Result<(),String> {Ok(())}
    /// Close an admitted request which did not reach a successful typed debit.
    fn finish_vehicle_purchase(&mut self)->Result<(),String> {Ok(())}
    /// Only call from locally validated garage purchase / charging path.
    fn pay_vehicle(&mut self, spend: GarageSpend, before: &Garage, profiles: &FleetProfiles) -> Result<(), String>;
    fn accept_ground(
        &mut self,
        stream: &GlobalStreamRender,
        disc: GroundDisc,
    ) -> Result<f64, String>;
    fn accept_object(
        &mut self,
        world: &World,
        scene: &SceneContactQuery<'_, '_>,
        frame: LocalFrame,
        ray: AimRay,
        witness: GroundWitness,
        radius: f32,
        budget: f64,
    ) -> Result<ObjectMarkResult, String>;
    fn notice_no_change(&mut self);
    fn notice_fault(&mut self, error: &str);
    /// Historical native proof script only; unified route has no proof/demo.
    fn legacy_demo(&mut self) -> Option<&mut GlobePlay> { None }
}

impl FleetAuthority for GlobePlay {
    fn frost(&self) -> &FrostSurface { &self.frost }
    fn economy(&self) -> &ForestEconomy { &self.economy }
    fn object_marks(&self) -> &dyn ConfirmedObjectFrostRead { &self.object_marks }
    fn snow_ready(&self) -> bool { self.snow_ready }
    fn fatal_visual(&self) -> bool { self.fatal_visual }
    fn shop_open(&self) -> bool { self.shop }
    fn foot_grounded(&self)->bool{self.runtime.movement().grounded()}
    fn replace_foot_runtime(&mut self, runtime: GlobalGameplayRuntime) -> Result<(), String> {
        self.runtime = runtime;
        Ok(())
    }
    fn suppress_foot_contact(&mut self) { self.valid_contact = false; }
    fn tick_foot_held_off(&mut self, dt: f64) { self.economy.tick_heat(dt, false, false); }
    fn pay_vehicle(&mut self, spend: GarageSpend, _before: &Garage, _profiles: &FleetProfiles) -> Result<(), String> { self.economy.pay_vehicle(spend.cost()) }
    fn accept_ground(&mut self, stream: &GlobalStreamRender, disc: GroundDisc) -> Result<f64, String> {
        let Some((hit, delta, before)) = ground_disc(&mut self.frost, &mut self.economy,
            false, disc.direction, disc.radius_m, disc.budget_m2)? else { return Ok(0.); };
        self.total_receipts += 1;
        self.visual_change_sequence = self.visual_change_sequence.saturating_add(1);
        if let Err(e) = self.notice_vehicle_delta(&delta, &before, stream) {
            self.fatal_visual = true;
            return Err(e);
        }
        Ok(hit.area)
    }
    fn accept_object(&mut self, world: &World, scene: &SceneContactQuery<'_, '_>,
        frame: LocalFrame, ray: AimRay, witness: GroundWitness, radius: f32, budget: f64,
    ) -> Result<ObjectMarkResult, String> {
        let mark = self.object_marks.confirm_reachable(world, scene, frame, ray, witness, radius, budget)
            .map_err(|e| format!("Gebäudekontakt: {e:?}"))?;
        if mark.changed { self.visual_change_sequence = self.visual_change_sequence.saturating_add(1); }
        Ok(mark)
    }
    fn notice_no_change(&mut self) { self.zero_receipts += 1; }
    fn notice_fault(&mut self, _error: &str) { self.fatal_visual = true; }
    fn legacy_demo(&mut self) -> Option<&mut GlobePlay> { Some(self) }
}

/// Immutable per-system presentation of the actual active route. The unified
/// native path never fabricates a GlobePlay or a guest wallet. Guest views
/// remain hidden until a real fleet/seat replication contract exists.
#[derive(SystemParam)]
pub(super) struct PlayRead<'w> {
    legacy: Option<Res<'w, GlobePlay>>,
    unified: Option<Res<'w, NativeSessionPlay>>,
}

pub(super) struct Presentation<'a> {
    pub legacy: bool,
    pub frost: &'a FrostSurface,
    pub economy: &'a ForestEconomy,
    pub root: &'a Path,
    pub status: &'a str,
    pub shop: bool,
    pub fatal_visual: bool,
    pub snow_ready: bool,
    pub foot_grounded: bool,
}
impl PlayRead<'_> {
    pub fn view(&self) -> Option<Presentation<'_>> {
        match (self.legacy.as_deref(), self.unified.as_deref()) {
            (Some(p), None) => Some(Presentation { legacy: true, frost: &p.frost,
                economy: &p.economy, root: &p.root, status: &p.status, shop: p.shop,
                fatal_visual: p.fatal_visual, snow_ready: p.snow_ready, foot_grounded:p.runtime.movement().grounded() }),
            (None, Some(p)) => Some(Presentation { legacy: false, frost: p.bridge.surface()?,
                economy: p.bridge.economy()?, root: &p.root, status: &p.status, shop: p.shop,
                fatal_visual: p.fatal_visual || p.bridge.fault().is_some(), snow_ready: p.snow_ready,
                foot_grounded:p.bridge.runtime().movement().grounded() }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod hd_wood_binding_source_tests {
    use super::*;
    struct Read;
    impl FleetWoodRead for Read {
        fn sweep_hull(&self,_:&OwnerTreeVehicleSweep)->OwnerTreeFootRead{OwnerTreeFootRead::Clear}
        fn foot_at(&self,_:DVec3,_:f64)->OwnerTreeFootRead{OwnerTreeFootRead::Clear}
    }
    #[test]
    fn selected_hd_never_reenters_legacy_or_foreign_world(){
        let world=WorldIdentity{epoch:3,profile:7};let read=Read;
        let selected=FleetWoodMode::Verified{world,read:&read};
        assert!(resolve_wood_binding(None,FleetWoodMode::Legacy).is_legacy());
        assert!(!resolve_wood_binding(None,selected).is_available());
        assert!(!resolve_wood_binding(Some(world),FleetWoodMode::Legacy).is_available());
        assert!(!resolve_wood_binding(Some(world),FleetWoodMode::Unavailable).is_available());
        assert!(!resolve_wood_binding(Some(WorldIdentity{epoch:4,..world}),selected).is_available());
        assert!(resolve_wood_binding(Some(world),selected).is_available());
    }
}
