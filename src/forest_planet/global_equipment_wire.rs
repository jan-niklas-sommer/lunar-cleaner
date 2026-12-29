//! Explicit V9 shared-tool shop/equipment and direct-action presentation.
//! No guest economy, new save format, or V8/legacy postcard discriminant.
use super::{ActionHint,ActionRay,ActionContact,ActionDenial};
use bevy::math::DVec3;
use serde::{Deserialize,Serialize};

pub(crate) const EQUIPMENT_WIRE_VERSION:u32=9;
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
    pub(crate) fn validate(self)->bool{usize::from(self.index)<DIRECT_COUNT&&self.generation>0}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) enum EquipmentOrderKind{Purchase,Equip,PurchaseAndEquip}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) struct EquipmentOrder {pub sequence:u64,pub expected_generation:u64,pub index:u8,pub kind:EquipmentOrderKind}
impl EquipmentOrder {
    fn validate(self)->bool{self.sequence>0&&self.expected_generation>0&&usize::from(self.index)<DIRECT_COUNT}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) enum EquipmentDenial{Access,StaleEquipment,Unavailable,NotOwned,EconomyRejected,Exhausted}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) enum EquipmentOrderOutcome{Granted{purchased:bool,equipped:GuestEquipment},Denied(EquipmentDenial)}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) struct EquipmentOrderResult{pub order:EquipmentOrder,pub outcome:EquipmentOrderOutcome}
impl EquipmentOrderResult{fn validate(self)->bool{
    if !self.order.validate(){return false;}
    match self.outcome{
        EquipmentOrderOutcome::Granted{purchased,equipped}=>equipped.validate()
            &&equipped.generation>=self.order.expected_generation
            &&equipped.generation<=self.order.expected_generation.saturating_add(1)
            &&(!purchased||self.order.kind!=EquipmentOrderKind::Equip)
            &&(if self.order.kind==EquipmentOrderKind::Purchase{equipped.generation==self.order.expected_generation}else{equipped.index==self.order.index}),
        EquipmentOrderOutcome::Denied(_)=>true,
    }
}}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) struct EquipmentOffer{pub price:f64,pub budget_m2:f64,pub reach_m:f32,pub radius_m:f32,pub step_s:f64}
impl EquipmentOffer{fn validate(self)->bool{
    self.price.is_finite()&&self.price>=0.&&self.budget_m2.is_finite()&&self.budget_m2>0.
        &&self.reach_m.is_finite()&&self.reach_m>0.&&self.reach_m<=60.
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
    pub(crate) fn validate(self)->Result<(),&'static str>{
        if self.serial==0||!self.equipped.validate()||!self.balance.is_finite()||self.balance<0.
            ||self.owned_mask&!ALL_MASK!=0||self.direct_mask&!DIRECT_MASK!=0||!self.owned(usize::from(self.equipped.index))
            ||self.offer(usize::from(self.equipped.index)).is_none(){return Err("invalid V9 equipment snapshot");}
        for (i,offer) in self.offers.into_iter().enumerate(){
            if offer.is_some()!=(self.direct_mask&(1<<i)!=0)||offer.is_some_and(|o|!o.validate()){
                return Err("invalid V9 direct catalogue terms");
            }
        }
        if self.last_order.is_some_and(|r|!r.validate()||matches!(r.outcome,EquipmentOrderOutcome::Granted{equipped,..}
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
impl GuestEquipmentRequest{pub(crate) fn validate(self)->Result<(),&'static str>{match self{
    Self::Subscribe|Self::Refresh=>Ok(()),Self::Shop(o) if o.validate()=>Ok(()),
    Self::Activate{sequence,equipped,hint} if sequence>0&&equipped.validate()&&match hint{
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
    pub(crate) fn validate(self)->Result<(),&'static str>{
        if self.command_sequence==0||self.source_sequence<self.command_sequence||!self.equipped.validate(){return Err("invalid V9 action frontier");}
        if let EquipmentActionOutcome::Accepted{ray,contact}=self.outcome{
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
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) enum HostEquipmentReply{Unsupported,Snapshot(EquipmentSnapshot),Decision(EquipmentActionDecision)}
impl HostEquipmentReply{pub(crate) fn validate(self)->Result<(),&'static str>{match self{
    Self::Unsupported=>Ok(()),Self::Snapshot(s)=>s.validate(),Self::Decision(d)=>d.validate(),
}}}
