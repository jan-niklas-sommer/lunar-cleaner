//! V8 guest Hauch activation and optional, opt-in social presentation. Not a save version,
//! new payment lane, or proof of a hit from a cumulative ACK. All fields are
//! fixed-size; the ordinary authenticated Forest header binds every packet.
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};

pub(crate) const ACTION_WIRE_VERSION: u32 = 8;
pub(crate) const MAX_ACTION_GUEST_WIRE_BYTES: usize = 128;
pub(crate) const MAX_ACTION_HOST_WIRE_BYTES: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum ActionHint {
    EligibleDirection([f64; 3]),
    NoEligible,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum GuestActionRequest {
    Subscribe,
    Activate { sequence: u64, hint: ActionHint },
    // Append only. Actor and pose are never supplied by a guest.
    Gesture(super::gesture_wire::Command),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum DirectNoContact { ExposedGround, Blocked, Miss }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ActionDenial {
    NoTrustedContact, StalePose, NotVisibleGround, InvalidPose, UnownedTool,
    OutOfReach, WrongAim, Cooldown, InvalidLedger,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ActionRay {
    pub eye_body: [f64; 3],
    pub forward_body: [f64; 3],
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum ActionContact {
    NoContact(DirectNoContact),
    Ground { point_body: [f64; 3], normal_body: [f64; 3], changed: bool },
    Object { point_body: [f64; 3], normal_body: [f64; 3], changed: bool, revision: u64 },
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum ActionOutcome {
    Denied(ActionDenial),
    /// Real direct Hauch action, even for an actual dry/air activation. No
    /// guessed hit point in that case, and no budget/area/equipment fields.
    Accepted { ray: ActionRay, contact: ActionContact },
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct GuestActionDecision {
    pub command_sequence: u64,
    pub source_sequence: u64,
    pub outcome: ActionOutcome,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum HostActionReply {
    Ready, Unsupported, Decision(GuestActionDecision),
    Gesture(super::gesture_wire::Snapshot),
}

fn unit(p: [f64;3])->bool {
    let p=DVec3::from_array(p);
    p.is_finite()&&(p.length_squared()-1.).abs()<=1e-6
}
fn body(p: [f64;3])->bool{
    let p=DVec3::from_array(p);
    p.is_finite()&&(1.0..=1.0e12).contains(&p.length())
}
impl GuestActionRequest {
    pub(crate) fn validate(self)->Result<(), &'static str>{
        match self {
            Self::Subscribe=>Ok(()),
            Self::Gesture(command)=>command.validate(),
            Self::Activate{sequence,hint} if sequence>0&&match hint{
                ActionHint::NoEligible=>true,ActionHint::EligibleDirection(d)=>unit(d)
            }=>Ok(()),
            _=>Err("invalid V8 guest activation"),
        }
    }
}
impl GuestActionDecision {
    pub(crate) fn validate(self)->Result<(), &'static str>{
        if self.command_sequence==0||self.source_sequence<self.command_sequence{return Err("invalid V8 action frontier");}
        if let ActionOutcome::Accepted{ray,contact}=self.outcome{
            if !body(ray.eye_body)||!unit(ray.forward_body){return Err("invalid V8 authority ray");}
            if matches!(contact,ActionContact::Object{changed:true,revision:0,..}){
                return Err("changed V8 object has no real mark revision");
            }
            match contact {
                ActionContact::NoContact(_)=>{},
                ActionContact::Ground{point_body,normal_body,..}|ActionContact::Object{point_body,normal_body,..}=>{
                    if !body(point_body)||!unit(normal_body){return Err("invalid V8 authority contact");}
                    let offset=DVec3::from_array(point_body)-DVec3::from_array(ray.eye_body);
                    // Hauch uses the approved standing ground gesture; a
                    // contact farther than this structural ceiling is never
                    // displayable. Actual reach is checked in host authority.
                    if offset.length()>4.||offset.try_normalize().is_none_or(|d|d.dot(DVec3::from_array(ray.forward_body))<1.-1e-6){
                        return Err("invalid V8 contact/ray relation");
                    }
                }
            }
        }
        Ok(())
    }
    pub(crate) fn ground_changed(self)->bool{
        matches!(self.outcome,ActionOutcome::Accepted{contact:ActionContact::Ground{changed:true,..},..})
    }
}
impl HostActionReply {
    pub(crate) fn validate(self)->Result<(), &'static str>{
        match self {
            Self::Decision(d)=>d.validate(),
            Self::Gesture(state)=>state.validate(),
            _=>Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_contact_has_no_impact_and_requires_real_frontier(){
        let d=GuestActionDecision{command_sequence:4,source_sequence:8,outcome:ActionOutcome::Accepted{
            ray:ActionRay{eye_body:[2001.,0.,0.],forward_body:[0.,0.,1.]},contact:ActionContact::NoContact(DirectNoContact::Miss)}};
        assert!(d.validate().is_ok());assert!(!d.ground_changed());
        assert!(GuestActionDecision{source_sequence:3,..d}.validate().is_err());
    }
    #[test]
    fn invalid_guest_direction_and_false_body_hit_reject(){
        assert!(GuestActionRequest::Activate{sequence:1,hint:ActionHint::EligibleDirection([2.,0.,0.])}.validate().is_err());
        let d=GuestActionDecision{command_sequence:1,source_sequence:2,outcome:ActionOutcome::Accepted{
            ray:ActionRay{eye_body:[2001.,0.,0.],forward_body:[0.,0.,1.]},contact:ActionContact::Ground{point_body:[2001.,0.,-1.],normal_body:[1.,0.,0.],changed:true}}};
        assert!(d.validate().is_err());
    }
}
