//! Explicit V9 shared-tool shop/equipment and direct-action presentation.
//! No guest economy, new save format, or V8/legacy postcard discriminant.
use super::{ActionHint,ActionRay,ActionContact,ActionDenial};
use bevy::math::DVec3;
use serde::{Deserialize,Serialize};

pub(crate) const EQUIPMENT_WIRE_VERSION:u32=9;
pub(crate) const CONFIGURED_EQUIPMENT_WIRE_VERSION:u32=10;
/// Explicit disjoint session capabilities; no V9 payload may activate the
/// configured catalogue or decode a V10 lifecycle reply.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum EquipmentWireMode { DirectV9, ConfiguredV10 }
impl EquipmentWireMode {
    pub(crate) fn version(self)->u32{match self{Self::DirectV9=>EQUIPMENT_WIRE_VERSION,Self::ConfiguredV10=>CONFIGURED_EQUIPMENT_WIRE_VERSION}}
    pub(crate) fn configured(self)->bool{self==Self::ConfiguredV10}
    pub(crate) fn allows(self,index:usize)->bool{index<(if self.configured(){EQUIPMENT_COUNT}else{DIRECT_COUNT})}
}
pub(crate) const MAX_EQUIPMENT_GUEST_WIRE_BYTES:usize=160;
pub(crate) const MAX_EQUIPMENT_HOST_WIRE_BYTES:usize=2048;
pub(crate) const EQUIPMENT_COUNT:usize=14;
pub(crate) const DIRECT_COUNT:usize=10;
pub(crate) const EQUIPMENT_IDS:[&str;EQUIPMENT_COUNT]=["atem","feuerstock","feuerzeug","sturmfeuerzeug","bunsenbrenner",
    "unkrautbrenner","doppel_unkrautbrenner","flammenwerfer","grosser_flammenwerfer","lava_gun",
    "lavawerfer","plasmapistole","plasmagewehr","plasmawerfer"];
const ALL_MASK:u16=(1<<EQUIPMENT_COUNT)-1;
const DIRECT_MASK:u16=(1<<DIRECT_COUNT)-1;
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) struct GuestEquipment {pub index:u8,pub generation:u64}
impl GuestEquipment {
    pub(crate) const fn initial()->Self{Self{index:0,generation:1}}
    pub(crate) fn validate(self)->bool{self.validate_for(EquipmentWireMode::DirectV9)}
    pub(crate) fn validate_for(self,mode:EquipmentWireMode)->bool{mode.allows(usize::from(self.index))&&self.generation>0}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) enum EquipmentOrderKind{Purchase,Equip,PurchaseAndEquip}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) struct EquipmentOrder {pub sequence:u64,pub expected_generation:u64,pub index:u8,pub kind:EquipmentOrderKind}
impl EquipmentOrder {
    fn validate_for(self,mode:EquipmentWireMode)->bool{self.sequence>0&&self.expected_generation>0&&mode.allows(usize::from(self.index))}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) enum EquipmentDenial{Access,StaleEquipment,Unavailable,NotOwned,EconomyRejected,Exhausted}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) enum EquipmentOrderOutcome{Granted{purchased:bool,equipped:GuestEquipment},Denied(EquipmentDenial)}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) struct EquipmentOrderResult{pub order:EquipmentOrder,pub outcome:EquipmentOrderOutcome}
impl EquipmentOrderResult{fn validate_for(self,mode:EquipmentWireMode)->bool{
    if !self.order.validate_for(mode){return false;}
    match self.outcome{
        EquipmentOrderOutcome::Granted{purchased,equipped}=>equipped.validate_for(mode)
            &&equipped.generation>=self.order.expected_generation
            &&equipped.generation<=self.order.expected_generation.saturating_add(1)
            &&(!purchased||self.order.kind!=EquipmentOrderKind::Equip)
            &&(if self.order.kind==EquipmentOrderKind::Purchase{equipped.generation==self.order.expected_generation}else{equipped.index==self.order.index}),
        EquipmentOrderOutcome::Denied(_)=>true,
    }
}}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) struct EquipmentOffer{pub price:f64,pub budget_m2:f64,pub reach_m:f32,pub radius_m:f32,pub step_s:f64}
// Structural limit for the V10 projectile lane only. V9 direct rays keep
// their existing bound. Actual ranges come from the Host's configured pulse.
const PROJECTILE_ENVELOPE_M:f32=128.;
impl EquipmentOffer{fn validate(self,index:usize)->bool{
    self.price.is_finite()&&self.price>=0.&&self.budget_m2.is_finite()&&self.budget_m2>0.
        &&self.reach_m.is_finite()&&self.reach_m>0.
        &&self.reach_m<=if index<DIRECT_COUNT{60.}else{PROJECTILE_ENVELOPE_M}
        &&self.radius_m.is_finite()&&self.radius_m>0.&&self.step_s.is_finite()&&self.step_s>0.
        &&(self.budget_m2/self.step_s).is_finite()
}}
/// Actual read-only shared Host wallet/catalogue. A configured tool may be
/// shared-owned but has no V9 direct offer until its real delayed route exists.
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) struct EquipmentSnapshot{
    pub serial:u64,pub source_sequence:u64,pub equipped:GuestEquipment,pub owned_mask:u16,
    pub direct_mask:u16,pub balance:f64,pub offers:[Option<EquipmentOffer>;EQUIPMENT_COUNT],
    pub last_order:Option<EquipmentOrderResult>,
}
impl EquipmentSnapshot{
    pub(crate) fn offer(&self,index:usize)->Option<EquipmentOffer>{self.offers.get(index).copied().flatten()}
    pub(crate) fn owned(&self,index:usize)->bool{index<EQUIPMENT_COUNT&&self.owned_mask&(1u16<<index)!=0}
    pub(crate) fn validate(self)->Result<(),&'static str>{self.validate_for(EquipmentWireMode::DirectV9)}
    pub(crate) fn validate_for(self,mode:EquipmentWireMode)->Result<(),&'static str>{
        if self.serial==0||!self.equipped.validate_for(mode)||!self.balance.is_finite()||self.balance<0.
            ||self.owned_mask&!ALL_MASK!=0||self.direct_mask&!DIRECT_MASK!=0||!self.owned(usize::from(self.equipped.index))
            ||self.offer(usize::from(self.equipped.index)).is_none(){return Err("invalid V9 equipment snapshot");}
        for (i,offer) in self.offers.into_iter().enumerate(){
            if offer.is_some()!=(if i<DIRECT_COUNT{self.direct_mask&(1<<i)!=0}else{mode.configured()})
                ||offer.is_some_and(|o|!o.validate(i)){
                return Err("invalid V9 direct catalogue terms");
            }
        }
        if self.last_order.is_some_and(|r|!r.validate_for(mode)||matches!(r.outcome,EquipmentOrderOutcome::Granted{equipped,..}
            if equipped!=self.equipped||!self.owned(usize::from(r.order.index)))){
            return Err("invalid V9 order result/snapshot relation");
        }
        Ok(())
    }
    pub(crate) fn successor(self,old:Self)->bool{
        self.serial>old.serial&&self.source_sequence>=old.source_sequence&&self.equipped.generation>=old.equipped.generation
            &&(self.equipped.generation!=old.equipped.generation||self.equipped.index==old.equipped.index)
            &&self.owned_mask&old.owned_mask==old.owned_mask&&self.direct_mask==old.direct_mask
            &&self.last_order.map_or(0,|r|r.order.sequence)>=old.last_order.map_or(0,|r|r.order.sequence)
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) enum GuestEquipmentRequest{
    Subscribe,Refresh,Shop(EquipmentOrder),
    Activate{sequence:u64,equipped:GuestEquipment,hint:ActionHint},
}
fn unit(p:[f64;3])->bool{let v=DVec3::from_array(p);v.is_finite()&&(v.length_squared()-1.).abs()<=1e-6}
fn body(p:[f64;3])->bool{let v=DVec3::from_array(p);v.is_finite()&&(1.0..=1.0e12).contains(&v.length())}
impl GuestEquipmentRequest{pub(crate) fn validate(self)->Result<(),&'static str>{self.validate_for(EquipmentWireMode::DirectV9)}
    pub(crate) fn validate_for(self,mode:EquipmentWireMode)->Result<(),&'static str>{match self{
    Self::Subscribe|Self::Refresh=>Ok(()),Self::Shop(o) if o.validate_for(mode)=>Ok(()),
    Self::Activate{sequence,equipped,hint} if sequence>0&&equipped.validate_for(mode)&&match hint{
        ActionHint::NoEligible=>true,ActionHint::EligibleDirection(d)=>unit(d)
    }=>Ok(()),_=>Err("invalid V9 equipment request"),
}}}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) enum EquipmentActionOutcome{
    Denied(ActionDenial),StaleEquipment,ShopPending,
    Accepted{ray:ActionRay,contact:ActionContact},
}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) struct EquipmentActionDecision{
    pub command_sequence:u64,pub source_sequence:u64,pub equipped:GuestEquipment,pub outcome:EquipmentActionOutcome,
}
impl EquipmentActionDecision{
    pub(crate) fn validate(self)->Result<(),&'static str>{self.validate_for(EquipmentWireMode::DirectV9)}
    pub(crate) fn validate_for(self,mode:EquipmentWireMode)->Result<(),&'static str>{
        if self.command_sequence==0||self.source_sequence<self.command_sequence||!self.equipped.validate_for(mode){return Err("invalid V9 action frontier");}
        if let EquipmentActionOutcome::Accepted{ray,contact}=self.outcome{
            if usize::from(self.equipped.index)>=DIRECT_COUNT{return Err("configured action requires real lifecycle witness");}
            if !body(ray.eye_body)||!unit(ray.forward_body)||matches!(contact,ActionContact::Object{changed:true,revision:0,..}){
                return Err("invalid V9 action ray/mark");
            }
            match contact{
                ActionContact::NoContact(_)=>{},
                ActionContact::Ground{point_body,normal_body,..}|ActionContact::Object{point_body,normal_body,..}=>{
                    if !body(point_body)||!unit(normal_body){return Err("invalid V9 contact");}
                    let offset=DVec3::from_array(point_body)-DVec3::from_array(ray.eye_body);
                    // Structural cap only. The actual configured direct reach
                    // is independently checked by the real Host route.
                    if offset.length()>60.||offset.try_normalize().is_none_or(|d|d.dot(DVec3::from_array(ray.forward_body))<1.-1e-6){
                        return Err("invalid V9 contact/ray relation");
                    }
                }
            }
        }
        Ok(())
    }
    pub(crate) fn ground_changed(self)->bool{matches!(self.outcome,EquipmentActionOutcome::Accepted{contact:ActionContact::Ground{changed:true,..},..})}
}
/// Read-only identity of one accepted configured *game* effect. The original
/// zero-area command and the actual queue's serial/mount generation remain
/// distinct; only the authoritative owner constructs a lifecycle read.
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) struct ConfiguredLaunchId{
    pub equipped:GuestEquipment,pub command_sequence:u64,pub source_sequence:u64,
    pub serial:u64,pub mount_generation:u64,
}
impl ConfiguredLaunchId{fn valid(self)->bool{
    self.equipped.validate_for(EquipmentWireMode::ConfiguredV10)&&usize::from(self.equipped.index)>=DIRECT_COUNT
        &&self.command_sequence>0&&self.source_sequence>=self.command_sequence&&self.serial>0&&self.mount_generation>0
}}
/// The due ground witness names the real canonical Host command, not the
/// earlier empty Guest activation/ACK. Object due has its exact canonical
/// mark revision and no invented ground receipt.
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) enum ConfiguredLifecyclePhase{
    ActivationOnly,
    Started{origin_body:[f64;3],end_body:[f64;3],due_owner_s:f64},
    Ground{source_sequence:u64,receipt_session:u64,receipt_command:u64,point_body:[f64;3],normal_body:Option<[f64;3]>,changed:bool},
    Object{source_sequence:u64,object_revision:u64,point_body:[f64;3],normal_body:Option<[f64;3]>,changed:bool},
    NoContact,Cancelled,
}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) struct ConfiguredLifecycle{pub launch:ConfiguredLaunchId,pub owner_now_s:f64,pub phase:ConfiguredLifecyclePhase}
impl ConfiguredLifecycle{
    pub(crate) fn validate(self)->Result<(),&'static str>{
        if !self.launch.valid()||!self.owner_now_s.is_finite()||self.owner_now_s<0.{return Err("invalid V10 lifecycle identity/time");}
        let point_ok=|p,n:Option<[f64;3]>|body(p)&&n.is_none_or(unit);
        let valid=match self.phase{
            ConfiguredLifecyclePhase::ActivationOnly|ConfiguredLifecyclePhase::NoContact|ConfiguredLifecyclePhase::Cancelled=>true,
            ConfiguredLifecyclePhase::Started{origin_body,end_body,due_owner_s}=>{
                let distance=DVec3::from_array(origin_body).distance(DVec3::from_array(end_body));
                body(origin_body)&&body(end_body)&&distance>0.&&distance<=f64::from(PROJECTILE_ENVELOPE_M)
                    &&due_owner_s.is_finite()&&due_owner_s>self.owner_now_s
            }
            ConfiguredLifecyclePhase::Ground{source_sequence,receipt_session,receipt_command,point_body,normal_body,..}=>
                source_sequence>self.launch.source_sequence&&receipt_session>0&&receipt_command>0&&receipt_command<=source_sequence&&point_ok(point_body,normal_body),
            ConfiguredLifecyclePhase::Object{source_sequence,object_revision,point_body,normal_body,changed}=>
                source_sequence>=self.launch.source_sequence&&(!changed||object_revision>0)&&point_ok(point_body,normal_body),
        };
        if !valid{return Err("invalid V10 lifecycle phase");}Ok(())
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) struct ConfiguredClock{pub source_sequence:u64,pub owner_now_s:f64}
impl ConfiguredClock{fn validate(self)->Result<(),&'static str>{
    if !self.owner_now_s.is_finite()||self.owner_now_s<0.{return Err("invalid V10 owner clock");}Ok(())}}
// Existing V9 discriminants are unchanged; appended variants are accepted
// ONLY under the explicit V10 header and mode.
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) enum HostEquipmentReply{Unsupported,Snapshot(EquipmentSnapshot),Decision(EquipmentActionDecision),
    ConfiguredLifecycle(ConfiguredLifecycle),ConfiguredClock(ConfiguredClock)}
impl HostEquipmentReply{pub(crate) fn validate(self)->Result<(),&'static str>{self.validate_for(EquipmentWireMode::DirectV9)}
    pub(crate) fn validate_for(self,mode:EquipmentWireMode)->Result<(),&'static str>{match self{
    Self::Unsupported=>Ok(()),Self::Snapshot(s)=>s.validate_for(mode),Self::Decision(d)=>d.validate_for(mode),
    Self::ConfiguredLifecycle(v) if mode.configured()=>v.validate(),Self::ConfiguredClock(v) if mode.configured()=>v.validate(),
    _=>Err("V10-only configured lifecycle in V9 lane"),
}}}

#[cfg(test)]
mod projectile_envelope_tests {
    use super::*;

    #[test]
    fn v10_projectile_offer_and_launch_fit_without_relaxing_direct_rays() {
        let offer = EquipmentOffer {
            price: 1., budget_m2: 1., reach_m: 100., radius_m: 1., step_s: 1.,
        };
        assert!(!offer.validate(DIRECT_COUNT-1));
        assert!(offer.validate(EQUIPMENT_COUNT-1));
        let flight = |distance| ConfiguredLifecycle {
            launch: ConfiguredLaunchId {
                equipped: GuestEquipment { index: (EQUIPMENT_COUNT-1) as u8, generation: 1 },
                command_sequence: 1, source_sequence: 1, serial: 1, mount_generation: 1,
            },
            owner_now_s: 1.,
            phase: ConfiguredLifecyclePhase::Started {
                origin_body: [0., 2000., 0.], end_body: [distance, 2000., 0.], due_owner_s: 2.,
            },
        };
        assert!(flight(f64::from(offer.reach_m)).validate().is_ok());
        for reach_m in [0., PROJECTILE_ENVELOPE_M+1., f32::NAN, f32::INFINITY] {
            assert!(!(EquipmentOffer { reach_m, ..offer }).validate(EQUIPMENT_COUNT-1));
            assert!(flight(f64::from(reach_m)).validate().is_err());
        }
    }
}
