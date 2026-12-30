//! E267: isolated, bounded Forest payload version 6.  This is a *presentation*
//! lane for the ONE actual Host-owned fleet. It does not drive, purchase,
//! thaw, decide a seat, run time, grant input or construct a second Garage.
//! The transport owner must negotiate this version against the authenticated
//! current binding and the actual frozen FleetProfiles before wiring it in.
//! The original v3 BodyPose remains exactly the standing-body protocol.
//!
//! Intended as a child of transport.rs (whose known header and foot validator
//! are reused). No dependency on native Fleet/Bevy UI in the legacy wire
//! examples. There are no unbounded Vec/string fields on the wire and no
//! guest drive or purchase request in this first host-driver capability.
use super::{BodyPose, SessionBinding, HEADER_LEN, valid_body_pose};
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};

pub(crate) const FLEET_WIRE_VERSION:u32=6;
pub(crate) const MAX_FLEET_HOST_WIRE_BYTES:usize=1024;
pub(crate) const MAX_FLEET_GUEST_WIRE_BYTES:usize=128;
const DIRECTION_EPS:f64=2.0e-5; // actual f32 chassis rotation, stored in body f64
const SCALAR_EPS:f64=1.0e-7;

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) enum FleetTier { GClass, Cessna, Unimog, Hovercraft, Ufo }
impl FleetTier {
    pub(crate) const ALL:[Self;5]=[Self::GClass,Self::Cessna,Self::Unimog,Self::Hovercraft,Self::Ufo];
    pub(crate) fn from_profile_id(id:&str)->Option<Self>{Some(match id {
        "g_klasse"=>Self::GClass,"cessna"=>Self::Cessna,"unimog"=>Self::Unimog,
        "hovercraft"=>Self::Hovercraft,"ufo"=>Self::Ufo,_=>return None,
    })}
    pub(crate) fn index(self)->usize{match self {
        Self::GClass=>0,Self::Cessna=>1,Self::Unimog=>2,Self::Hovercraft=>3,Self::Ufo=>4,
    }}
}
/// Non-wire inputs from the *same* validated frozen FleetProfiles used by
/// ExtendedProfileIdentity. The native typed caller maps actual profile.id,
/// travel/maximum physical clearance/capacity, can_heat() and device dimensions.
/// A road tier's optional suspension hop envelope is a validation bound for
/// measured tyre clearance, not a flight capability or a motion command.
/// Neither a guest nor a wire frame can supply/override this value.
#[derive(Clone,Copy,Debug)]
pub(crate) struct FrozenTierTerms {
    pub tier:FleetTier,
    pub travel_speed_m_s:f64,
    pub max_altitude_m:f64,
    pub capacity_kwh:f64,
    pub can_heat:bool,
    pub width_m:f64,
    pub aim_m:f64,
    pub front_fan_m:f64,
    pub front_lead_m:f64,
    pub front_z_m:f64,
    pub aux_y_m:f64,
    pub aux_z_m:f64,
    /// Selected immutable E291 [pitch, bank, ground tilt, landing tilt].
    /// None preserves every historical V6 acceptance rule and packet byte.
    pub cessna_flight:Option<[f64;4]>,
}
#[derive(Clone,Copy,Debug,PartialEq)]
struct TierLimit { speed:f64, altitude:f64, battery:f64, heating:bool, visual_span_m:f64, cessna_flight:Option<[f64;4]> }
/// Immutable, per-profile checks for bounded host-authored data. This is
/// intentionally not serialized; actual session construction must bind the
/// same frozen-profile digest already negotiated by E249. No permissive
/// fallback table or caller-supplied runtime world/gear/cost from the guest.
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct FleetWireLimits { profile:u64, radius_m:f64, tiers:[TierLimit;5] }
// Only private fields built from fully validated finite frozen terms, so
// the equality law is valid (no NaN). Identity also carries exact digest.
impl Eq for FleetWireLimits {}
impl FleetWireLimits {
    pub(crate) fn profile_id(&self)->u64{self.profile}
    pub(crate) fn from_frozen_terms(profile:u64,radius_m:f64,terms:[FrozenTierTerms;5])->Result<Self,String>{
        if profile==0||!radius_m.is_finite()||!(1.0..=1.0e12).contains(&radius_m) {return Err("fleet frozen world/profile invalid".into());}
        let energy_free=terms[0].capacity_kwh.to_bits()==0.0_f64.to_bits();
        let mut tiers=[TierLimit{speed:0.,altitude:0.,battery:0.,heating:false,visual_span_m:0.,cessna_flight:None};5];
        for (i,p) in terms.into_iter().enumerate(){
            if p.tier!=FleetTier::ALL[i] || !p.travel_speed_m_s.is_finite()||p.travel_speed_m_s<=0.
                || (if energy_free {p.capacity_kwh.to_bits()!=0.0_f64.to_bits()}
                    else {!p.capacity_kwh.is_finite()||p.capacity_kwh<=0.})
                || ![p.max_altitude_m,p.width_m,p.aim_m,p.front_fan_m,p.front_lead_m].into_iter().all(|v|v.is_finite()&&v>=0.)
                || !p.front_z_m.is_finite()||!p.aux_y_m.is_finite()||!p.aux_z_m.is_finite()
                // Match current actual VehicleProfile::can_heat() exactly.
                // Future Cessna equipment requires the real frozen profile
                // and this capability contract to be updated together.
                ||p.can_heat!=matches!(p.tier,FleetTier::Unimog|FleetTier::Hovercraft|FleetTier::Ufo) {
                return Err("invalid or reordered actual fleet tier terms".into());
            }
            if let Some([pitch,bank,ground,landing])=p.cessna_flight {
                if p.tier!=FleetTier::Cessna||!energy_free||p.can_heat
                    ||![pitch,bank,ground,landing].into_iter().all(|v|v.is_finite()&&v>0.)
                    ||pitch>0.50||bank>0.80||ground>pitch.min(bank)||landing>pitch.min(bank){
                    return Err("invalid selected Cessna attitude envelope".into());
                }
            }
            // A conservative physical envelope for visual witnesses only.
            // It is never a contact radius, shot grant, terrain limit or
            // second heat calculation. Include real mount offsets and flight
            // altitude, and treat width and aim as separate physical terms.
            let span=p.aim_m+p.width_m*0.5+p.front_fan_m*0.5+p.front_lead_m+p.front_z_m.abs()+p.aux_y_m.abs()+p.aux_z_m.abs()+p.max_altitude_m;
            if !span.is_finite()||p.can_heat&&(p.width_m<=0.||span<=0.) {return Err("invalid actual fleet visual envelope".into());}
            tiers[i]=TierLimit{speed:p.travel_speed_m_s,altitude:p.max_altitude_m,battery:p.capacity_kwh,
                heating:p.can_heat,visual_span_m:span,cessna_flight:p.cessna_flight};
        }
        Ok(Self{profile,radius_m,tiers})
    }
    fn binding(&self,b:SessionBinding)->Result<(),String>{
        if b.world.epoch==0||b.world.profile!=self.profile||b.peer==0||b.session==0 {
            Err("foreign fleet session/profile".into())
        }else{Ok(())}
    }
    fn foot(&self,p:BodyPose)->bool {valid_body_pose(p)&&self.body_point(p.foot_body)}
    fn body_point(&self,p:[f64;3])->bool {
        let p=DVec3::from_array(p);
        p.is_finite()&&(1.0..=1.0e12).contains(&p.length())&&(self.radius_m*0.5..=self.radius_m*1.5).contains(&p.length())
    }
}

/// The new lane never invents a parked foot pose for an occupied vehicle.
/// Its driver is the actual Host. Guest driver/passenger control is NOT
/// enabled by this subscription. A guest remains an ordinary real foot peer.
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) enum HostPresence { Foot(BodyPose), Driver { rig_generation:u64 } }
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) enum FleetVisualMode { #[default] Off, Auto, Manual }
/// These witnesses may be displayed only after the actual paired frost /
/// object replication frontier arrives. No paid area, requested target,
/// grant, hit power or vehicle heat geometry comes from these records.
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) enum FleetVisualHit {
    Ground { direction:[f64;3] },
    Object { body:[f64;3], normal:[f64;3] },
}
#[derive(Clone,Copy,Debug,Default,PartialEq,Serialize,Deserialize)]
pub(crate) struct FleetVisualWork {
    pub mode:FleetVisualMode,
    pub active:bool,
    pub aim_body:Option<[f64;3]>,
    /// A bounded selected *actual* confirmed contact per real device lane,
    /// not a synthesized hit. A miss/empty field remains None.
    pub front:Option<FleetVisualHit>,
    pub auxiliary:Option<FleetVisualHit>,
}
impl FleetVisualWork {
    fn inactive(self)->bool{!self.active&&self.front.is_none()&&self.auxiliary.is_none()}
}
/// Mechanical/presentation chassis transform from the same existing Fleet
/// pose and actual body-space frame. No orbit camera-as-foot conversion.
/// The adapter must supply the actual current frozen tier and its live
/// battery and selected device state. Guest may only render this record.
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) struct FleetRigPose {
    pub generation:u64,
    pub tier:FleetTier,
    pub origin_body:[f64;3],
    pub forward:[f64;3],
    pub up:[f64;3],
    pub altitude_m:f64,
    pub speed_m_s:f64,
    pub steer:f64,
    pub battery_kwh:f64,
    pub work:FleetVisualWork,
}
fn unit(v:DVec3)->bool{v.is_finite()&&(v.length_squared()-1.).abs()<=DIRECTION_EPS}
fn bounded(v:f64,lo:f64,hi:f64)->bool{v.is_finite()&&v>=lo-SCALAR_EPS&&v<=hi+SCALAR_EPS}
impl FleetRigPose {
    fn check(&self,l:&FleetWireLimits,driven:bool)->Result<(),String>{
        let p=l.tiers[self.tier.index()];
        let origin=DVec3::from_array(self.origin_body);
        let forward=DVec3::from_array(self.forward);let up=DVec3::from_array(self.up);
        if self.generation==0||!l.body_point(self.origin_body)||!unit(forward)||!unit(up)
            ||forward.dot(up).abs()>DIRECTION_EPS||up.dot(origin.normalize())<=0.
            ||!bounded(self.altitude_m,0.,p.altitude)||!bounded(self.speed_m_s,-p.speed,p.speed)
            ||!bounded(self.steer,-1.,1.)
            || (if p.battery==0. {self.battery_kwh.to_bits()!=0.0_f64.to_bits()}
                else {!bounded(self.battery_kwh,0.,p.battery)}) {
            return Err("invalid actual fleet chassis/profile read".into());
        }
        if let Some([pitch_limit,bank_limit,ground_limit,_landing_limit])=p.cessna_flight {
            // Same actual body basis sent by the authoritative selected
            // aircraft. Reconstruct the local radial level basis, never
            // trust cosmetic bank or introduce another movement integrator.
            let radial=origin.normalize();
            let pitch=forward.dot(radial).clamp(-1.,1.).asin();
            let level_up=(radial-forward*forward.dot(radial)).try_normalize()
                .ok_or("selected Cessna has no radial attitude basis")?;
            let right=forward.cross(level_up).try_normalize().ok_or("selected Cessna right basis missing")?;
            let bank=up.dot(right).atan2(up.dot(level_up));
            let (pitch_cap,bank_cap)=if self.altitude_m<=SCALAR_EPS{(ground_limit,ground_limit)}else{(pitch_limit,bank_limit)};
            if self.speed_m_s < -SCALAR_EPS||(!driven&&self.altitude_m>SCALAR_EPS)
                ||pitch.abs()>pitch_cap+DIRECTION_EPS||bank.abs()>bank_cap+DIRECTION_EPS {
                return Err("selected Cessna exceeds frozen flight attitude/speed envelope".into());
            }
        }
        let work=self.work;
        if (!p.heating&&(work.mode!=FleetVisualMode::Off||!work.inactive()||work.aim_body.is_some()))
            ||(!driven&&(self.speed_m_s.abs()>SCALAR_EPS||!work.inactive()
                ||matches!(self.tier,FleetTier::GClass|FleetTier::Unimog)&&self.altitude_m>SCALAR_EPS))
            ||(work.active&&work.mode==FleetVisualMode::Off)
            ||(!work.active&&(work.front.is_some()||work.auxiliary.is_some())){
            return Err("fleet parked/transport/heat-state mismatch".into());
        }
        let body_near=|body:[f64;3]|l.body_point(body)&&origin.distance(DVec3::from_array(body))<=p.visual_span_m+SCALAR_EPS;
        if work.aim_body.is_some_and(|body|!body_near(body)){return Err("fleet aim outside frozen visual envelope".into());}
        for hit in [work.front,work.auxiliary].into_iter().flatten(){
            let valid=match hit {
                FleetVisualHit::Ground{direction}=>{let q=DVec3::from_array(direction);
                    unit(q)&&q.distance(origin.normalize())*l.radius_m<=p.visual_span_m+SCALAR_EPS},
                FleetVisualHit::Object{body,normal}=>body_near(body)&&unit(DVec3::from_array(normal)),
            };
            if !valid{return Err("invalid confirmed fleet visual contact".into());}
        }
        Ok(())
    }
}

/// The only guest packet currently defined for version 6. Actual drive
/// inputs will require a separately agreed authenticated capability/seat
/// generation protocol; no hidden vehicle authority in this request.
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) enum FleetSubscription { SubscribeHostFleetPose }
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) struct FleetPoseFrame {
    pub sequence:u64,              // allocated only by per-binding send lane
    pub host_tick:u64,             // same existing actual Host control tick
    pub confirmed_frame:u64,       // actual E249 owner clock serial, NOT dt
    pub source_sequence:u64,       // actual canonical thaw/area frontier
    pub object_revision:u64,       // actual host object mark frontier
    pub guest_accepted_through:u64,
    pub guest_simulated_through:u64,
    pub host:HostPresence,
    pub guest:BodyPose,             // real authenticated host-owned foot peer
    pub vehicle:Option<FleetRigPose>,
}
impl FleetPoseFrame {
    fn check(&self,l:&FleetWireLimits,guest_sent_through:u64)->Result<(),String>{
        if self.sequence==0||self.host_tick==0||self.guest_accepted_through>guest_sent_through
            ||self.guest_simulated_through>self.guest_accepted_through||!l.foot(self.guest){
            return Err("invalid fleet frame or future guest-input frontier".into());
        }
        let driver=match self.host {
            HostPresence::Foot(p) if l.foot(p)=>None,
            HostPresence::Foot(_)=>return Err("invalid real host foot body".into()),
            HostPresence::Driver{rig_generation} if rig_generation!=0=>Some(rig_generation),
            HostPresence::Driver{..}=>return Err("invalid host vehicle driver generation".into()),
        };
        if let Some(v)=self.vehicle {
            if self.confirmed_frame==0||driver.is_some_and(|g|g!=v.generation){
                return Err("vehicle without actual confirmed owner frame/matching seat".into());
            }
            v.check(l,driver.is_some())?;
            for hit in [v.work.front,v.work.auxiliary].into_iter().flatten(){
                if matches!(hit,FleetVisualHit::Ground{..})&&self.source_sequence==0 ||
                    matches!(hit,FleetVisualHit::Object{..})&&self.object_revision==0 {
                    return Err("fleet visual contact has no actual receipt frontier".into());
                }
            }
        }else if driver.is_some(){return Err("host driver has no matching chassis".into());}
        Ok(())
    }
    /// Real guest visual adapter still gates on active binding, freshness,
    /// successful receipt application and actual replicated object revision.
    /// This read must never trigger simulation or credit a second receipt.
    pub(crate) fn contacts_ready(&self,applied_source:u64,applied_object_revision:Option<u64>)->bool {
        let Some(v)=self.vehicle else{return false;};
        if !v.work.active||(v.work.front.is_none()&&v.work.auxiliary.is_none())||applied_source<self.source_sequence {return false;}
        if [v.work.front,v.work.auxiliary].into_iter().flatten().any(|hit|matches!(hit,FleetVisualHit::Object{..})){
            return applied_object_revision.is_some_and(|r|r>=self.object_revision);
        }
        true
    }
}

/// Strict bounded serialization of the separate payload type. The actual
/// transport header keeps its existing magic/version/direction/identity
/// checks. Do NOT pass this through the older v1/v3 HostPacket enum decoder.
fn encode<T:Serialize>(v:&T,max_wire:usize)->Result<Vec<u8>,String>{
    let body=postcard::to_stdvec(v).map_err(|e|e.to_string())?;
    if body.len()>max_wire-HEADER_LEN {return Err("fleet wire payload too large".into());}
    Ok(body)
}
fn decode<T:serde::de::DeserializeOwned>(bytes:&[u8],max_wire:usize)->Result<T,String>{
    if bytes.len()>max_wire-HEADER_LEN{return Err("fleet wire payload too large".into());}
    let (value,rest)=postcard::take_from_bytes(bytes).map_err(|e|e.to_string())?;
    if !rest.is_empty(){return Err("fleet wire trailing bytes".into());}
    Ok(value)
}
pub(crate) fn encode_subscription(v:FleetSubscription)->Result<Vec<u8>,String>{encode(&v,MAX_FLEET_GUEST_WIRE_BYTES)}
pub(crate) fn decode_subscription(body:&[u8])->Result<FleetSubscription,String>{decode(body,MAX_FLEET_GUEST_WIRE_BYTES)}
pub(crate) fn encode_pose_payload(v:&FleetPoseFrame)->Result<Vec<u8>,String>{encode(v,MAX_FLEET_HOST_WIRE_BYTES)}
pub(crate) fn decode_pose_payload(body:&[u8])->Result<FleetPoseFrame,String>{decode(body,MAX_FLEET_HOST_WIRE_BYTES)}

#[derive(Default)]
struct Frontier { last:Option<FleetPoseFrame>, max_rig_generation:u64 }
impl Frontier {
    fn next_sequence(&self)->Result<u64,String>{self.last.map_or(0,|p|p.sequence).checked_add(1).ok_or_else(||"fleet pose sequence exhausted".into())}
    fn check(&self,p:&FleetPoseFrame,l:&FleetWireLimits,guest_sent_through:u64)->Result<(),String>{
        p.check(l,guest_sent_through)?;
        if p.sequence!=self.next_sequence()? {return Err("stale/discontinuous fleet pose sequence".into());}
        if let Some(old)=self.last {
            if p.host_tick<=old.host_tick||p.confirmed_frame<old.confirmed_frame||p.source_sequence<old.source_sequence
                ||p.object_revision<old.object_revision||p.guest_accepted_through<old.guest_accepted_through
                ||p.guest_simulated_through<old.guest_simulated_through {
                return Err("fleet authoritative frontier regressed".into());
            }
            // The same actually confirmed owner frame may be republished as
            // a stationary/modal keepalive. It cannot grant a new chassis or
            // seat or advance a canonical paid/object frontier.
            if p.confirmed_frame==old.confirmed_frame {
                let seat=|h|match h{HostPresence::Foot(_)=>None,HostPresence::Driver{rig_generation}=>Some(rig_generation)};
                let chassis=|v:Option<FleetRigPose>|v.map(|v|(v.generation,v.tier));
                if seat(p.host)!=seat(old.host)||chassis(p.vehicle)!=chassis(old.vehicle)
                    ||p.source_sequence!=old.source_sequence||p.object_revision!=old.object_revision {
                    return Err("fleet seat/receipt changed without new owner frame".into());
                }
                if let (Some(a),Some(b))=(old.vehicle,p.vehicle) {
                    // The adapter publishes a stable mechanical chassis
                    // transform per confirmed owner frame, not cosmetic
                    // wall-time bob. A modal may only stop active movement.
                    if a.origin_body!=b.origin_body||a.forward!=b.forward||a.up!=b.up
                        ||a.altitude_m.to_bits()!=b.altitude_m.to_bits()||a.battery_kwh.to_bits()!=b.battery_kwh.to_bits()
                        ||(b.speed_m_s!=a.speed_m_s&&b.speed_m_s!=0.)
                        ||(b.steer!=a.steer&&b.steer!=0.)
                        ||(!a.work.active&&b.work.active)
                        ||(b.work.mode!=a.work.mode&&b.work.mode!=FleetVisualMode::Off)
                        ||(b.work.aim_body.is_some()&&b.work.aim_body!=a.work.aim_body)
                        ||b.work.front.is_some()&&b.work.front!=a.work.front
                        ||b.work.auxiliary.is_some()&&b.work.auxiliary!=a.work.auxiliary {
                        return Err("fleet physical/work state advanced without owner frame".into());
                    }
                }
            }
        }
        if let Some(v)=p.vehicle {
            if v.generation<self.max_rig_generation || (v.generation==self.max_rig_generation&&
                self.last.and_then(|p|p.vehicle).is_none_or(|old|old.generation!=v.generation||old.tier!=v.tier)){
                return Err("retired/foreign fleet rig generation".into());
            }
        }
        Ok(())
    }
    fn commit(&mut self,p:FleetPoseFrame){
        if let Some(v)=p.vehicle{self.max_rig_generation=self.max_rig_generation.max(v.generation);}
        self.last=Some(p);
    }
}
/// A Host lane is created only on the actually authenticated *current*
/// binding where the frozen fleet capability exists. Reset/replace on the
/// real network disconnect/rejoin. A subscriber cannot choose its binding.
/// One bounded send slot supplied by existing PreviewCoopHost; a failed
/// try_send consumes no sequence and never holds the old canonical queue.
pub(crate) struct HostFleetLane { binding:SessionBinding, limits:FleetWireLimits, subscribed:bool, frontier:Frontier }
impl HostFleetLane {
    pub(crate) fn new(binding:SessionBinding,limits:FleetWireLimits)->Result<Self,String>{
        limits.binding(binding)?;Ok(Self{binding,limits,subscribed:false,frontier:Frontier::default()})
    }
    pub(crate) fn subscribe(&mut self,actual:SessionBinding,_request:FleetSubscription)->Result<(),String>{
        if actual!=self.binding{return Err("foreign fleet subscriber".into());}
        self.subscribed=true;Ok(()) // idempotent on this link; no sequence reset
    }
    pub(crate) fn subscribed(&self,actual:SessionBinding)->bool{actual==self.binding&&self.subscribed}
    /// Candidate must come from the actual Host owner after full confirmed
    /// frame dispatch (including guest foot authority and fleet receipts).
    /// Caller supplies actual accepted movement frontier, not a packet hint.
    /// The closure must enqueue exactly the resulting packet on this same
    /// binding; return true only when existing bounded queue accepted it.
    pub(crate) fn try_publish(&mut self,actual:SessionBinding,mut candidate:FleetPoseFrame,guest_accepted_through:u64,
        enqueue:impl FnOnce(&FleetPoseFrame)->Result<bool,String>)->Result<bool,String>{
        if !self.subscribed(actual){return Err("fleet pose not negotiated for active binding".into());}
        if candidate.sequence!=0{return Err("fleet sequence must be minted by actual send lane".into());}
        candidate.sequence=self.frontier.next_sequence()?;
        self.frontier.check(&candidate,&self.limits,guest_accepted_through)?;
        if !enqueue(&candidate)?{return Ok(false);}
        self.frontier.commit(candidate);Ok(true)
    }
}
/// Guest is a read-only subscriber. None before actual subscribe succeeds,
/// on another binding, or after owner drops/replaces this connection-lane.
/// Guest continues to use the real host-replicated `guest` foot BodyPose.
pub(crate) struct GuestFleetLane { binding:SessionBinding, limits:FleetWireLimits, requested:bool, frontier:Frontier }
impl GuestFleetLane {
    pub(crate) fn new(binding:SessionBinding,limits:FleetWireLimits)->Result<Self,String>{
        limits.binding(binding)?;Ok(Self{binding,limits,requested:false,frontier:Frontier::default()})
    }
    pub(crate) fn try_request(&mut self,actual:SessionBinding,send:impl FnOnce(FleetSubscription)->Result<(),String>)->Result<(),String>{
        if actual!=self.binding{return Err("foreign fleet subscription binding".into());}
        if !self.requested{send(FleetSubscription::SubscribeHostFleetPose)?;self.requested=true;}
        Ok(())
    }
    /// Caller has verified actual trusted Host-role v6 transport header and
    /// supplies the guest's own accepted send frontier (next_movement-1).
    pub(crate) fn accept(&mut self,actual:SessionBinding,p:FleetPoseFrame,guest_sent_through:u64)->Result<(),String>{
        if actual!=self.binding||!self.requested{return Err("unsolicited/foreign fleet host frame".into());}
        self.frontier.check(&p,&self.limits,guest_sent_through)?;
        self.frontier.commit(p);Ok(())
    }
    /// Actual native guest controls must apply their existing pose freshness
    /// and session-ready gate; no new wall clock inside this wire lane.
    pub(crate) fn confirmed(&self,actual:SessionBinding)->Option<&FleetPoseFrame>{
        if actual!=self.binding||!self.requested{return None;}
        self.frontier.last.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replica::WorldIdentity;
    fn binding(session:u64)->SessionBinding{SessionBinding::new(WorldIdentity{epoch:7,profile:11},2,session).unwrap()}
    fn terms()->[FrozenTierTerms;5]{std::array::from_fn(|i|FrozenTierTerms{
        tier:FleetTier::ALL[i],travel_speed_m_s:20.,max_altitude_m:if i==1||i==4{100.}else{0.},capacity_kwh:10.,
        can_heat:i>=2,width_m:if i>=2{12.}else{0.},aim_m:if i>=2{25.}else{0.},front_fan_m:0.,front_lead_m:0.,front_z_m:0.,aux_y_m:0.,aux_z_m:0.,cessna_flight:None,
    })}
    fn limits()->FleetWireLimits{FleetWireLimits::from_frozen_terms(11,2000.,terms()).unwrap()}
    fn foot()->BodyPose{BodyPose{foot_body:[0.,2000.,0.],heading:[0.,0.,-1.],camera_origin:[0.,2001.6,0.],
        camera_forward:[0.,0.,-1.],camera_up:[0.,1.,0.],camera_right:[1.,0.,0.],grounded:true,crouched:false}}
    fn frame()->FleetPoseFrame{FleetPoseFrame{sequence:0,host_tick:1,confirmed_frame:0,source_sequence:0,object_revision:0,
        guest_accepted_through:0,guest_simulated_through:0,host:HostPresence::Foot(foot()),guest:foot(),vehicle:None}}
    fn rig(tier:FleetTier,generation:u64)->FleetRigPose{FleetRigPose{generation,tier,origin_body:[0.,2000.,0.],
        forward:[0.,0.,-1.],up:[0.,1.,0.],altitude_m:0.,speed_m_s:0.,steer:0.,battery_kwh:10.,work:default_work()}}
    fn default_work()->FleetVisualWork{FleetVisualWork::default()}
    #[test]
    fn selected_cessna_accepts_actual_attitude_and_rejects_reverse_overbank_and_parked_air() {
        let mut rows=terms();for row in &mut rows{row.capacity_kwh=0.;}
        rows[1].cessna_flight=Some([0.42,0.68,0.26,0.24]);
        let selected=FleetWireLimits::from_frozen_terms(11,2000.,rows).unwrap();
        let pose=|pitch:f64,bank:f64|{let f=DVec3::new(0.,pitch.sin(),-pitch.cos());
            let u0=DVec3::new(0.,pitch.cos(),pitch.sin());let r=f.cross(u0);
            FleetRigPose{origin_body:[0.,2010.,0.],forward:f.to_array(),up:(u0*bank.cos()+r*bank.sin()).to_array(),
                altitude_m:10.,speed_m_s:15.,battery_kwh:0.,..rig(FleetTier::Cessna,1)}};
        let good=pose(0.3,0.55);assert!(good.check(&selected,true).is_ok());
        assert!(pose(0.48,0.2).check(&selected,true).is_err());
        assert!(pose(0.2,0.72).check(&selected,true).is_err());
        assert!(FleetRigPose{speed_m_s:-1.,..good}.check(&selected,true).is_err());
        assert!(FleetRigPose{speed_m_s:0.,..good}.check(&selected,false).is_err());
        assert!(FleetRigPose{altitude_m:0.,..good}.check(&selected,true).is_err());
    }
    #[test]
    fn energy_free_wire_accepts_only_exact_zero_and_preserves_five_tiers() {
        let mut rows=terms();
        for row in &mut rows {row.capacity_kwh=0.;}
        let l=FleetWireLimits::from_frozen_terms(11,2000.,rows).unwrap();
        for tier in FleetTier::ALL {
            let zero=FleetRigPose{battery_kwh:0.,..rig(tier,1)};
            assert!(zero.check(&l,true).is_ok());
            for value in [f64::NAN,-0.,-0.00000001,0.00000001,10.] {
                assert!(FleetRigPose{battery_kwh:value,..zero}.check(&l,true).is_err());
            }
        }
        rows[1].capacity_kwh=1.;
        assert!(FleetWireLimits::from_frozen_terms(11,2000.,rows).is_err());
    }
    #[test]
    fn subscription_and_failed_send_never_consume_pose_sequence(){
        let b=binding(1);let mut h=HostFleetLane::new(b,limits()).unwrap();let mut g=GuestFleetLane::new(b,limits()).unwrap();
        assert!(h.try_publish(b,frame(),0,|_|Ok(true)).is_err());
        assert!(g.try_request(binding(2),|_|Ok(())).is_err());
        g.try_request(b,|r|h.subscribe(b,r)).unwrap();
        assert!(!h.try_publish(b,frame(),0,|v|{assert_eq!(v.sequence,1);Ok(false)}).unwrap());
        assert!(h.try_publish(b,frame(),0,|v|{assert_eq!(v.sequence,1);g.accept(b,*v,0)?;Ok(true)}).unwrap());
        assert_eq!(g.confirmed(b).unwrap().sequence,1);assert!(g.confirmed(binding(2)).is_none());
    }
    #[test]
    fn actual_driver_and_real_guest_foot_no_missing_chassis(){
        let b=binding(1);let mut h=HostFleetLane::new(b,limits()).unwrap();let mut g=GuestFleetLane::new(b,limits()).unwrap();
        g.try_request(b,|r|h.subscribe(b,r)).unwrap();
        h.try_publish(b,frame(),0,|v|{g.accept(b,*v,0)?;Ok(true)}).unwrap();
        let mut p=frame();p.host_tick=2;p.confirmed_frame=1;p.host=HostPresence::Driver{rig_generation:1};
        assert!(h.try_publish(b,p,0,|_|Ok(true)).is_err());p.vehicle=Some(rig(FleetTier::Ufo,2));
        assert!(h.try_publish(b,p,0,|_|Ok(true)).is_err());p.vehicle=Some(rig(FleetTier::Ufo,1));
        assert!(h.try_publish(b,p,0,|v|{g.accept(b,*v,0)?;Ok(true)}).unwrap());
        let confirmed=*g.confirmed(b).unwrap();assert_eq!(confirmed.host,HostPresence::Driver{rig_generation:1});
        assert_eq!(confirmed.guest,foot());assert_eq!(confirmed.vehicle.unwrap().tier,FleetTier::Ufo);
        assert!(g.accept(b,confirmed,0).is_err());
    }
    #[test]
    fn road_crest_preserves_confirmed_chassis_and_still_requires_a_driver() {
        let binding=binding(1);
        for tier in [FleetTier::GClass,FleetTier::Unimog] {
            let mut rows=terms();
            rows[tier.index()].max_altitude_m=1.5;
            let contracted=FleetWireLimits::from_frozen_terms(binding.world.profile,2000.,rows).unwrap();
            let mut host=HostFleetLane::new(binding,contracted.clone()).unwrap();
            let mut guest=GuestFleetLane::new(binding,contracted.clone()).unwrap();
            guest.try_request(binding,|r|host.subscribe(binding,r)).unwrap();
            let angle=0.24_f64;
            let mut airborne=rig(tier,1);
            airborne.origin_body=[0.,2000.8,0.];
            airborne.forward=[0.,angle.sin(),-angle.cos()];
            airborne.up=[0.,angle.cos(),angle.sin()];
            airborne.altitude_m=0.8; airborne.speed_m_s=12.;
            assert!(airborne.check(&limits(),true).is_err()); // old zero-hop profile
            assert!(FleetRigPose{altitude_m:1.6,..airborne}.check(&contracted,true).is_err());
            assert!(FleetRigPose{speed_m_s:0.,..airborne}.check(&contracted,false).is_err());
            let mut offer=frame();offer.confirmed_frame=1;
            offer.host=HostPresence::Driver{rig_generation:1};offer.vehicle=Some(airborne);
            assert!(host.try_publish(binding,offer,0,|p|{
                guest.accept(binding,decode_pose_payload(&encode_pose_payload(p)?)?,0)?; Ok(true)
            }).unwrap());
            assert_eq!(guest.confirmed(binding).unwrap().vehicle,Some(airborne));
            let mut landing=offer;landing.host_tick+=1;landing.confirmed_frame+=1;
            landing.vehicle=Some(rig(tier,1));
            assert!(host.try_publish(binding,landing,0,|p| {guest.accept(binding,*p,0)?;Ok(true)}).unwrap());
            assert_eq!(guest.confirmed(binding).unwrap().vehicle,landing.vehicle);
        }
    }
    #[test]
    fn structural_bounds_and_no_unconfirmed_or_transport_heat(){
        let l=limits();let mut p=frame();p.sequence=1;p.confirmed_frame=1;p.host=HostPresence::Driver{rig_generation:1};
        let mut v=rig(FleetTier::GClass,1);v.work.mode=FleetVisualMode::Auto;v.work.active=true;p.vehicle=Some(v);
        assert!(p.check(&l,0).is_err());v=rig(FleetTier::Ufo,1);v.speed_m_s=21.;p.vehicle=Some(v);assert!(p.check(&l,0).is_err());
        v.speed_m_s=0.;v.origin_body=[f64::NAN,0.,0.];p.vehicle=Some(v);assert!(p.check(&l,0).is_err());
        v=rig(FleetTier::Ufo,1);v.work.mode=FleetVisualMode::Auto;v.work.active=true;
        v.work.front=Some(FleetVisualHit::Ground{direction:[0.,-1.,0.]});p.vehicle=Some(v);assert!(p.check(&l,0).is_err());
        v.work.front=Some(FleetVisualHit::Object{body:[1.,2000.,0.],normal:[0.,1.,0.]});p.vehicle=Some(v);
        p.source_sequence=4;p.object_revision=2;assert!(p.check(&l,0).is_ok());
        assert!(!p.contacts_ready(3,Some(2)));assert!(!p.contacts_ready(4,Some(1)));assert!(p.contacts_ready(4,Some(2)));
        p.host=HostPresence::Foot(foot());assert!(p.check(&l,0).is_err());
    }
    #[test]
    fn stale_rig_reappearance_and_same_frame_seat_changes_rejected(){
        let b=binding(1);let mut h=HostFleetLane::new(b,limits()).unwrap();h.subscribe(b,FleetSubscription::SubscribeHostFleetPose).unwrap();
        let mut p=frame();p.confirmed_frame=1;p.host=HostPresence::Driver{rig_generation:9};p.vehicle=Some(rig(FleetTier::Unimog,9));
        h.try_publish(b,p,0,|_|Ok(true)).unwrap();p.host_tick=2;p.host=HostPresence::Foot(foot());p.vehicle=None;
        assert!(h.try_publish(b,p,0,|_|Ok(true)).is_err());p.confirmed_frame=2;h.try_publish(b,p,0,|_|Ok(true)).unwrap();
        p.host_tick=3;p.confirmed_frame=3;p.vehicle=Some(rig(FleetTier::Unimog,9));assert!(h.try_publish(b,p,0,|_|Ok(true)).is_err());
        p.vehicle=Some(rig(FleetTier::Cessna,10));p.guest_accepted_through=1;
        assert!(h.try_publish(b,p,0,|_|Ok(true)).is_err());h.try_publish(b,p,1,|_|Ok(true)).unwrap();
    }
    #[test]
    fn same_frame_is_only_stop_and_current_frozen_tier_roles_are_exact(){
        let mut bad=terms();bad[1].can_heat=true;bad[1].width_m=12.;bad[1].aim_m=12.;
        assert!(FleetWireLimits::from_frozen_terms(11,2000.,bad).is_err());
        let mut bad=terms();bad[2].can_heat=false;assert!(FleetWireLimits::from_frozen_terms(11,2000.,bad).is_err());
        let b=binding(1);let mut h=HostFleetLane::new(b,limits()).unwrap();h.subscribe(b,FleetSubscription::SubscribeHostFleetPose).unwrap();
        let mut p=frame();p.confirmed_frame=1;p.host=HostPresence::Driver{rig_generation:1};
        let mut v=rig(FleetTier::Unimog,1);v.speed_m_s=5.;v.steer=0.4;
        v.work.mode=FleetVisualMode::Auto;v.work.active=true;v.work.aim_body=Some([0.,2000.,-2.]);
        p.vehicle=Some(v);h.try_publish(b,p,0,|_|Ok(true)).unwrap();p.host_tick=2;
        for changed in [FleetRigPose{speed_m_s:-5.,..v},FleetRigPose{steer:-0.4,..v},
            FleetRigPose{work:FleetVisualWork{mode:FleetVisualMode::Manual,..v.work},..v},
            FleetRigPose{work:FleetVisualWork{aim_body:Some([0.,2000.,-3.]),..v.work},..v}] {
            p.vehicle=Some(changed);assert!(h.try_publish(b,p,0,|_|Ok(true)).is_err());
        }
        p.vehicle=Some(FleetRigPose{speed_m_s:0.,steer:0.,work:FleetVisualWork::default(),..v});
        assert!(h.try_publish(b,p,0,|_|Ok(true)).unwrap());assert!(!p.contacts_ready(0,Some(0)));
    }
    #[test]
    fn payload_fixed_and_bounded_no_decode_trailing_or_wrong_binding(){
        let mut p=frame();p.sequence=1;let mut body=encode_pose_payload(&p).unwrap();assert_eq!(p,decode_pose_payload(&body).unwrap());
        body.push(0);assert!(decode_pose_payload(&body).is_err());assert!(decode_pose_payload(&[0;MAX_FLEET_HOST_WIRE_BYTES]).is_err());
        let s=FleetSubscription::SubscribeHostFleetPose;let encoded=encode_subscription(s).unwrap();assert_eq!(decode_subscription(&encoded).unwrap(),s);
        let mut wrong=binding(1);wrong.world.profile=12;assert!(HostFleetLane::new(wrong,limits()).is_err());
    }
}
