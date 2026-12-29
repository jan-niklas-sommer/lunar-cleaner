//! Optional V11 Host-to-Guest accepted Hauch observations. Separate from
//! V8-V10 guest commands/equipment; no command, debit or heat authority.
use super::{ActionRay,ActionContact,ActionOutcome,GuestActionDecision};
use serde::{Deserialize,Serialize};

pub(crate) const REMOTE_BREATH_WIRE_VERSION:u32=11;
pub(crate) const MAX_REMOTE_BREATH_GUEST_BYTES:usize=128;
pub(crate) const MAX_REMOTE_BREATH_HOST_BYTES:usize=512;

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) enum RemoteHostBreathRequest{Subscribe}

/// The envelope is the actual receiving guest binding. This payload names
/// the *different*, canonical HOST_PEER's original applied command, never
/// a guest command or an acknowledgement. Initially only actual accepted
/// ground/object Hauch; there is no local dry/no-contact admission proof yet.
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) struct RemoteHostBreath{
    pub host_session:u64,
    pub command_sequence:u64,
    pub source_sequence:u64,
    pub ray:ActionRay,
    pub contact:ActionContact,
}
impl RemoteHostBreath{
    pub(crate) fn validate(self)->Result<(),&'static str>{
        if self.host_session==0||matches!(self.contact,ActionContact::NoContact(_)){
            return Err("V11 observation requires real accepted Host contact");
        }
        // Same narrower existing Hauch ray/contact structural validation.
        GuestActionDecision{command_sequence:self.command_sequence,source_sequence:self.source_sequence,
            outcome:ActionOutcome::Accepted{ray:self.ray,contact:self.contact}}.validate()
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) enum RemoteHostBreathReply{Ready,Unsupported,Observed(RemoteHostBreath)}
impl RemoteHostBreathReply{
    pub(crate) fn validate(self)->Result<(),&'static str>{match self{Self::Observed(v)=>v.validate(),_=>Ok(())}}
}
