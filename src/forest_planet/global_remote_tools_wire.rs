//! Optional V13 read-only original Host tool observation. The receiving
//! Guest binding is in the existing authenticated Forest header; the payload
//! names the actual originating Host session/current equipment and accepted
//! presentation evidence. No command, new gameplay, wallet or pose authority.
use super::{ActionRay,ActionContact,EquipmentActionDecision,EquipmentActionOutcome,EquipmentWireMode,GuestEquipment,
    ConfiguredLaunchId,ConfiguredLifecycle,ConfiguredLifecyclePhase,DIRECT_COUNT,EQUIPMENT_COUNT};
use serde::{Deserialize,Serialize};

pub(crate) const REMOTE_TOOLS_WIRE_VERSION:u32=13;
pub(crate) const MAX_REMOTE_TOOLS_GUEST_BYTES:usize=128;
pub(crate) const MAX_REMOTE_TOOLS_HOST_BYTES:usize=1024;
pub(crate) const REMOTE_TOOLS_EVENT_SLOTS:usize=4;

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) enum RemoteHostToolsRequest{Subscribe}

/// The Host's selected tool, NOT the receiving Guest's equipment or an
/// authorization token. A new generation is assigned by the actual owner
/// when selection changes. Index zero is exclusively the existing V11 Hauch.
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) struct RemoteHostToolEquipment{pub index:u8,pub generation:u64}
impl RemoteHostToolEquipment{
    fn validate(self)->bool{self.generation>0&&(1..EQUIPMENT_COUNT).contains(&usize::from(self.index))}
    // Reuse the unchanged existing V9/V10 *structural* shape validator.
    // This temporary value is neither transmitted as Guest equipment nor
    // used as a selection/command grant. Its source is the actual Host stamp.
    fn shape_equipment(self)->GuestEquipment{GuestEquipment{index:self.index,generation:self.generation}}
}
/// Exact current read-only Host equipment selection and authoritative
/// frontier. None has no drawable prop/other-tool action (Hauch or unavailable).
/// Generation remains nonzero even on None; a receiver never guesses a tool
/// from the preceding event or substitutes a local inventory selection.
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) struct RemoteHostToolStamp{
    pub host_session:u64,pub generation:u64,pub index:Option<u8>,
    pub source_sequence:u64,pub confirmed_frame:u64,
    /// Existing configured queue's actual session-local owner time, exact
    /// f64 bits. Present only for the current configured original tool. It
    /// is not WorldTime phase, wall clock, or an extra simulation source.
    pub configured_owner_bits:Option<u64>,
}
impl RemoteHostToolStamp{
    pub(crate) fn equipment(self)->Option<RemoteHostToolEquipment>{
        Some(RemoteHostToolEquipment{index:self.index?,generation:self.generation})
    }
    pub(crate) fn configured_owner_s(self)->Option<f64>{self.configured_owner_bits.map(f64::from_bits)}
    pub(crate) fn validate(self)->Result<(),&'static str>{
        let configured=self.index.is_some_and(|i|usize::from(i)>=DIRECT_COUNT);
        if self.host_session==0||self.generation==0||self.equipment().is_some_and(|e|!e.validate())
            ||configured!=self.configured_owner_bits.is_some()
            ||self.configured_owner_bits.is_some_and(|bits|{
                let t=f64::from_bits(bits);!t.is_finite()||t<0.||(t==0.&&bits!=0)
            }){
            return Err("invalid V13 Host equipment stamp");
        }Ok(())
    }
}
/// Exact existing accepted Host launch command and configured queue serial.
/// The separate due receipt identity is carried by the existing phase type;
/// no additional action, area, price or independent time is supplied.
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) struct RemoteHostConfiguredLaunch{
    pub command_sequence:u64,pub source_sequence:u64,pub serial:u64,pub mount_generation:u64,
}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) enum RemoteHostToolEvent{
    Direct{equipment:RemoteHostToolEquipment,command_sequence:u64,source_sequence:u64,ray:ActionRay,contact:ActionContact},
    Configured{equipment:RemoteHostToolEquipment,launch:RemoteHostConfiguredLaunch,owner_now_s:f64,phase:ConfiguredLifecyclePhase},
}
impl RemoteHostToolEvent{
    pub(crate) fn equipment(self)->RemoteHostToolEquipment{match self{Self::Direct{equipment,..}|Self::Configured{equipment,..}=>equipment}}
    pub(crate) fn matches_catalogue(self,actual:Option<&super::EquipmentSnapshot>)->bool{
        match self{
            Self::Configured{equipment,launch,owner_now_s,phase:phase@ConfiguredLifecyclePhase::Started{..}}=>
                actual.is_some_and(|c|ConfiguredLifecycle{
                    launch:ConfiguredLaunchId{equipped:equipment.shape_equipment(),command_sequence:launch.command_sequence,
                        source_sequence:launch.source_sequence,serial:launch.serial,mount_generation:launch.mount_generation},
                    owner_now_s,phase,
                }.matches_catalogue(c)),
            _=>true,
        }
    }
    pub(crate) fn validate(self,stamp:RemoteHostToolStamp)->Result<(),&'static str>{
        stamp.validate()?;
        let equipment=self.equipment();
        if stamp.equipment()!=Some(equipment)||stamp.confirmed_frame==0{return Err("V13 event differs from current Host stamp");}
        match self{
            Self::Direct{command_sequence,source_sequence,ray,contact,..}=>{
                // The original local Host direct path has no canonical dry
                // command. No invented empty action/impact to mirror audio.
                if usize::from(equipment.index)>=DIRECT_COUNT||source_sequence>stamp.source_sequence
                    ||matches!(contact,ActionContact::NoContact(_)){
                    return Err("invalid V13 actual direct observation");
                }
                EquipmentActionDecision{command_sequence,source_sequence,equipped:equipment.shape_equipment(),
                    outcome:EquipmentActionOutcome::Accepted{ray,contact}}.validate_for(EquipmentWireMode::DirectV9)
            }
            Self::Configured{launch,owner_now_s,phase,..}=>{
                if usize::from(equipment.index)<DIRECT_COUNT||launch.source_sequence>stamp.source_sequence
                    ||stamp.configured_owner_s().is_none_or(|now|!owner_now_s.is_finite()||owner_now_s>now){
                    return Err("invalid V13 actual configured observation");
                }
                match phase{
                    ConfiguredLifecyclePhase::Ground{source_sequence,receipt_session,..}
                        if source_sequence>stamp.source_sequence||receipt_session!=stamp.host_session=>
                            return Err("foreign V13 actual due ground receipt"),
                    ConfiguredLifecyclePhase::Object{source_sequence,..} if source_sequence>stamp.source_sequence=>
                            return Err("future V13 actual object receipt"),
                    _=>{},
                }
                // The V10 phase validator is purely a bounded presentation
                // shape check. V13 then requires the actual Host's own due
                // command/session at the enclosing receiver, not Guest data.
                ConfiguredLifecycle{launch:ConfiguredLaunchId{equipped:equipment.shape_equipment(),
                    command_sequence:launch.command_sequence,source_sequence:launch.source_sequence,
                    serial:launch.serial,mount_generation:launch.mount_generation},owner_now_s,phase}.validate()
            }
        }
    }
}
/// One bounded optical frame. Indexed fixed slots prevent an unbounded Vec
/// or a retained backlog. Each event independently repeats the exact current
/// Host selection identity to prevent mislabeling a delayed effect after shop.
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) struct RemoteHostToolsFrame{
    pub stamp:RemoteHostToolStamp,pub events:[Option<RemoteHostToolEvent>;REMOTE_TOOLS_EVENT_SLOTS],
}
impl RemoteHostToolsFrame{
    pub(crate) fn validate(self)->Result<(),&'static str>{
        self.stamp.validate()?;
        let mut empty=false;
        for (i,event) in self.events.iter().copied().enumerate(){
            let Some(event)=event else{empty=true;continue;};
            if empty{return Err("non-canonical V13 event slots");}
            event.validate(self.stamp)?;
            // Exactly one direct local command per owner frame. Configured
            // launch and terminal may coexist, but contradictory repeated
            // identities or a later Started for the same serial never can.
            for previous in self.events[..i].iter().copied().flatten(){
                match (previous,event){
                    (RemoteHostToolEvent::Direct{..},RemoteHostToolEvent::Direct{..})=>return Err("duplicate V13 direct frame action"),
                    (RemoteHostToolEvent::Configured{launch:a,owner_now_s:t,phase:p,..},
                        RemoteHostToolEvent::Configured{launch:b,owner_now_s:u,phase:q,..}) if a.serial==b.serial=>{
                        let ConfiguredLifecyclePhase::Started{due_owner_s,..}=p else{return Err("duplicate V13 configured lifecycle");};
                        if a!=b||u<t||matches!(q,ConfiguredLifecyclePhase::Started{..}|ConfiguredLifecyclePhase::ActivationOnly)
                            ||(!matches!(q,ConfiguredLifecyclePhase::Cancelled)&&u<due_owner_s){
                            return Err("inconsistent V13 configured terminal");
                        }
                    },_=>{},
                }
            }
        }Ok(())
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) enum RemoteHostToolsReply{Ready,Unsupported,Frame(RemoteHostToolsFrame)}
impl RemoteHostToolsReply{
    pub(crate) fn validate(self)->Result<(),&'static str>{match self{Self::Frame(f)=>f.validate(),_=>Ok(())}}
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::DirectNoContact;
    fn stamp(index:Option<u8>)->RemoteHostToolStamp{RemoteHostToolStamp{host_session:19,generation:3,index,source_sequence:7,confirmed_frame:5,
        configured_owner_bits:index.filter(|i|usize::from(*i)>=DIRECT_COUNT).map(|_|2.0f64.to_bits())}}
    fn direct(index:u8)->RemoteHostToolEvent{RemoteHostToolEvent::Direct{
        equipment:RemoteHostToolEquipment{index,generation:3},command_sequence:4,source_sequence:6,
        ray:ActionRay{eye_body:[2001.7,0.,0.],forward_body:[0.,0.,1.]},
        contact:ActionContact::Ground{point_body:[2001.7,0.,1.],normal_body:[1.,0.,0.],changed:true},
    }}
    #[test]
    fn actual_shape_indices_and_false_contact_rejected(){
        for i in 1..DIRECT_COUNT as u8{assert!(direct(i).validate(stamp(Some(i))).is_ok());}
        assert!(direct(0).validate(stamp(Some(0))).is_err());
        assert!(direct(DIRECT_COUNT as u8).validate(stamp(Some(DIRECT_COUNT as u8))).is_err());
        let RemoteHostToolEvent::Direct{equipment,command_sequence,source_sequence,ray,..}=direct(1)else{unreachable!()};
        let dry=RemoteHostToolEvent::Direct{equipment,command_sequence,source_sequence,ray,contact:ActionContact::NoContact(DirectNoContact::Miss)};
        assert!(dry.validate(stamp(Some(1))).is_err());
        assert!(direct(1).validate(stamp(None)).is_err());
        assert!(direct(1).validate(stamp(Some(2))).is_err());
        assert!(RemoteHostToolsFrame{stamp:stamp(Some(1)),events:[Some(direct(1)),None,Some(direct(1)),None]}.validate().is_err());
        assert!(RemoteHostToolsFrame{stamp:stamp(Some(1)),events:[Some(direct(1)),Some(direct(1)),None,None]}.validate().is_err());
    }
    #[test]
    fn actual_index13_remote_start_has_configured_bound_not_direct_cap(){
        let launch=RemoteHostConfiguredLaunch{command_sequence:1,source_sequence:2,serial:1,mount_generation:2};
        let event=|index,d|RemoteHostToolEvent::Configured{
            equipment:RemoteHostToolEquipment{index,generation:3},launch,owner_now_s:1.,
            phase:ConfiguredLifecyclePhase::Started{origin_body:[2001.7,0.,0.],end_body:[2001.7,d,0.],due_owner_s:4.}};
        assert!(event(13,100.).validate(stamp(Some(13))).is_ok());
        assert!(event(13,100.001).validate(stamp(Some(13))).is_err());
        assert!(event(12,61.).validate(stamp(Some(12))).is_err());
        assert!(event(10,40.001).validate(stamp(Some(10))).is_err());
        assert!(!event(13,99.).matches_catalogue(None));
    }
    #[test]
    fn configured_terminal_requires_same_host_receipt_and_source_bound(){
        let equipment=RemoteHostToolEquipment{index:10,generation:3};
        let launch=RemoteHostConfiguredLaunch{command_sequence:3,source_sequence:4,serial:9,mount_generation:2};
        let start=RemoteHostToolEvent::Configured{equipment,launch,owner_now_s:1.,phase:ConfiguredLifecyclePhase::Started{
            origin_body:[2001.7,0.,0.],end_body:[2001.7,0.,1.],due_owner_s:2.}};
        let ground=|session,source|RemoteHostToolEvent::Configured{equipment,launch,owner_now_s:2.,phase:ConfiguredLifecyclePhase::Ground{
            source_sequence:source,receipt_session:session,receipt_command:5,point_body:[2001.7,0.,1.],normal_body:Some([1.,0.,0.]),changed:true}};
        let s=stamp(Some(10));
        assert!(start.validate(s).is_ok());assert!(ground(19,7).validate(s).is_ok());
        assert_eq!(s.configured_owner_s(),Some(2.));
        assert!(RemoteHostToolStamp{configured_owner_bits:None,..s}.validate().is_err());
        for invalid in [f64::NAN,f64::INFINITY,-1.,-0.]{
            assert!(RemoteHostToolStamp{configured_owner_bits:Some(invalid.to_bits()),..s}.validate().is_err());
        }
        assert!(RemoteHostToolStamp{configured_owner_bits:Some(1.0f64.to_bits()),..stamp(Some(1))}.validate().is_err());
        assert!(ground(19,7).validate(RemoteHostToolStamp{configured_owner_bits:Some(1.9f64.to_bits()),..s}).is_err());
        assert!(ground(20,7).validate(s).is_err());assert!(ground(19,8).validate(s).is_err());
        assert!(RemoteHostToolsFrame{stamp:s,events:[Some(start),Some(ground(19,7)),None,None]}.validate().is_ok());
        assert!(RemoteHostToolsFrame{stamp:s,events:[Some(ground(19,7)),Some(start),None,None]}.validate().is_err());
    }
}
