//! V18 read-only dynamic companion for the explicitly selected V17 combined
//! HD world. No activation, collider, ownership, work, purchase or control
//! authority. Use only the actual authenticated current V17 challenge and
//! native original Host pose source; the receiver independently proves its
//! current frozen source/geometry and canonical accepted clock.
use super::*;

pub(crate) const HD_COMBINED_DYNAMIC_WIRE_VERSION:u32=18;
pub(crate) const MAX_HD_COMBINED_DYNAMIC_ROBOTS:usize=64;
const MAGIC:[u8;8]=*b"FRHDDYN1";
const SCHEMA:u16=1;
const FRONTIER_BYTES:usize=8*8;
const FIXED_BYTES:usize=HEADER_LEN+1+FRONTIER_BYTES;
const BODY_HEADER_BYTES:usize=56;
const ROBOT_BYTES:usize=64;
pub(crate) const MAX_HD_COMBINED_DYNAMIC_HOST_BYTES:usize=FIXED_BYTES+BODY_HEADER_BYTES+MAX_HD_COMBINED_DYNAMIC_ROBOTS*ROBOT_BYTES;
pub(crate) const MAX_HD_COMBINED_DYNAMIC_GUEST_BYTES:usize=FIXED_BYTES;

// Deliberately independent tags: the historical transport path-only examples
// do not need to import the actual industry/Jetpack domain or mutable Robot.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum CombinedDynamicRobotKind{Small,Large}
impl CombinedDynamicRobotKind{
    fn tag(self)->u8{match self{Self::Small=>0,Self::Large=>1}}
    fn read(v:u8)->Result<Self,WireError>{match v{0=>Ok(Self::Small),1=>Ok(Self::Large),_=>Err(malformed("unknown combined dynamic robot kind"))}}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum CombinedDynamicRobotActivity{Idle,Paused,WaitingSupply,Blocked,Travelling,Working,Complete}
impl CombinedDynamicRobotActivity{
    fn tag(self)->u8{match self{Self::Idle=>0,Self::Paused=>1,Self::WaitingSupply=>2,Self::Blocked=>3,Self::Travelling=>4,Self::Working=>5,Self::Complete=>6}}
    fn read(v:u8)->Result<Self,WireError>{match v{0=>Ok(Self::Idle),1=>Ok(Self::Paused),2=>Ok(Self::WaitingSupply),3=>Ok(Self::Blocked),
        4=>Ok(Self::Travelling),5=>Ok(Self::Working),6=>Ok(Self::Complete),_=>Err(malformed("unknown combined dynamic robot activity"))}}
}
/// Real paid original robot identity and actual current Host body/support
/// heading. No velocity/extrapolation or remote route/work command. `moved`
/// is the native actual presentation read, not a permission to move. The
/// receiver must recompute the original same-bank support plane and validate
/// both body point and heading; wire shape is never a collision witness.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct CombinedDynamicRobotRead{
    pub id:u32,pub kind:CombinedDynamicRobotKind,pub activity:CombinedDynamicRobotActivity,pub moved:bool,
    pub ground:DVec3,pub heading:DVec3,
    // Actual accepted canonical per-frame robot receipt, never inferred
    // from activity. The owner also checks its exact frozen profile cap.
    pub confirmed_m2:f64,
}
impl CombinedDynamicRobotRead{
    fn validate(self)->Result<(),WireError>{
        let len=self.ground.length_squared();let h=self.heading.length_squared();
        if !self.ground.is_finite()||!len.is_finite()||len<=0.||!self.heading.is_finite()||!h.is_finite()
            ||(h-1.).abs()>1e-5||self.ground.try_normalize().is_none_or(|up|up.dot(self.heading).abs()>1e-5)
            ||!self.confirmed_m2.is_finite()||self.confirmed_m2<0.||self.confirmed_m2==0.&&self.confirmed_m2.to_bits()!=0
            ||(self.confirmed_m2>0.)!=(self.activity==CombinedDynamicRobotActivity::Working){
            return Err(malformed("invalid combined dynamic robot body or tangent heading"));
        }
        Ok(())
    }
    fn same_exact(self,next:Self)->bool{self.id==next.id&&self.kind==next.kind&&self.activity==next.activity&&self.moved==next.moved
        &&self.ground.to_array().map(f64::to_bits)==next.ground.to_array().map(f64::to_bits)
        &&self.heading.to_array().map(f64::to_bits)==next.heading.to_array().map(f64::to_bits)
        &&self.confirmed_m2.to_bits()==next.confirmed_m2.to_bits()}
    fn put(self,bytes:&mut Vec<u8>){bytes.extend(self.id.to_le_bytes());bytes.extend([self.kind.tag(),self.activity.tag(),u8::from(self.moved),0]);
        for v in self.ground.to_array().into_iter().chain(self.heading.to_array()){bytes.extend(v.to_bits().to_le_bytes());}
        bytes.extend(self.confirmed_m2.to_bits().to_le_bytes());}
    fn read(bytes:&[u8])->Result<Self,WireError>{
        if bytes.len()!=ROBOT_BYTES||bytes[7]!=0||bytes[6]>1{return Err(malformed("invalid combined dynamic robot row flags or width"));}
        let v=|offset:usize|f64::from_bits(at_u64(bytes,offset));
        let r=Self{id:u32::from_le_bytes(bytes[..4].try_into().unwrap()),kind:CombinedDynamicRobotKind::read(bytes[4])?,
            activity:CombinedDynamicRobotActivity::read(bytes[5])?,moved:bytes[6]==1,
            ground:DVec3::new(v(8),v(16),v(24)),heading:DVec3::new(v(32),v(40),v(48)),confirmed_m2:v(56)};
        r.validate()?;Ok(r)
    }
}
/// Actual selected paid Host pack read. Absence means no paid pack, never a
/// synthetic full reserve. Power can be positive on the last consumed slice
/// even when reserve reaches zero. The actual immutable profile independently
/// bounds reserve capacity; current authoritative Host body/seat pose is still
/// required to attach a visible pack. No JetpackStep or Guest input comes here.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct CombinedDynamicJetpackRead{pub reserve_s:f64,pub thrust:f32,pub ignition:u64}
impl CombinedDynamicJetpackRead{
    fn validate(self)->Result<(),WireError>{
        if !self.reserve_s.is_finite()||self.reserve_s<0.||self.reserve_s==0.&&self.reserve_s.to_bits()!=0
            ||!self.thrust.is_finite()||!(0. ..=1.).contains(&self.thrust)||self.thrust==0.&&self.thrust.to_bits()!=0
            ||self.ignition==u64::MAX||self.thrust>0.&&self.ignition==0{return Err(malformed("invalid combined dynamic actual Jetpack read"));}
        Ok(())
    }
    fn same_exact(self,next:Self)->bool{self.reserve_s.to_bits()==next.reserve_s.to_bits()&&self.thrust.to_bits()==next.thrust.to_bits()&&self.ignition==next.ignition}
}
/// Exact currently offered static lease plus dynamic source/frame/stamp.
/// Stamp is a diagnostic/comparison aid only, NOT auth or native proof.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct HdCombinedDynamicFrontier{
    pub challenge:HdCombinedTopologyChallenge,pub source:u64,pub frame:u64,pub stamp:u64,
}
impl HdCombinedDynamicFrontier{
    fn validate(self)->Result<(),WireError>{
        let c=self.challenge;
        if c.serial==0||c.static_stamp==0||c.frame==0&&(c.source!=0||c.industry_revision!=0)
            ||self.stamp==0||self.source<c.source||self.frame<c.frame||self.frame==0&&self.source!=0{
            return Err(malformed("invalid combined dynamic static/current frontier"));
        }Ok(())
    }
    fn put(self,bytes:&mut Vec<u8>){let c=self.challenge;
        for v in [c.serial,c.source,c.frame,c.industry_revision,c.static_stamp,self.source,self.frame,self.stamp]{bytes.extend(v.to_le_bytes());}}
    fn read(bytes:&[u8])->Result<Self,WireError>{
        if bytes.len()!=FRONTIER_BYTES{return Err(malformed("invalid combined dynamic frontier length"));}
        let c=HdCombinedTopologyChallenge{serial:at_u64(bytes,0),source:at_u64(bytes,8),frame:at_u64(bytes,16),industry_revision:at_u64(bytes,24),static_stamp:at_u64(bytes,32)};
        let f=Self{challenge:c,source:at_u64(bytes,40),frame:at_u64(bytes,48),stamp:at_u64(bytes,56)};
        f.validate()?;Ok(f)
    }
}
fn at_u64(bytes:&[u8],offset:usize)->u64{u64::from_le_bytes(bytes[offset..offset+8].try_into().unwrap())}

/// One bounded same-Host canonical read. The adapter verifies its exact paid
/// roster against V17 structural rows and current original model/profile,
/// never infers payment from a wire tag. Clock is the existing V5 owner clock.
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct HdCombinedDynamicFrame{
    binding:SessionBinding,frontier:HdCombinedDynamicFrontier,clock:WorldTimeSnapshot,
    robots:Vec<CombinedDynamicRobotRead>,jetpack:Option<CombinedDynamicJetpackRead>,
}
impl HdCombinedDynamicFrame{
    pub(crate) fn new(binding:SessionBinding,challenge:HdCombinedTopologyChallenge,source:u64,clock:WorldTimeSnapshot,
        robots:Vec<CombinedDynamicRobotRead>,jetpack:Option<CombinedDynamicJetpackRead>)->Result<Self,WireError>{
        binding.validate()?;clock.validate(binding.world.profile).map_err(malformed)?;
        validate_rows(clock.confirmed_frame,&robots,jetpack)?;
        let payload=encode_body(clock,&robots,jetpack);
        let frontier=HdCombinedDynamicFrontier{challenge,source,frame:clock.confirmed_frame,stamp:body_stamp(binding,challenge,source,clock.confirmed_frame,&payload)};
        frontier.validate()?;
        Ok(Self{binding,frontier,clock,robots,jetpack})
    }
    pub(crate) fn binding(&self)->SessionBinding{self.binding}
    pub(crate) fn frontier(&self)->HdCombinedDynamicFrontier{self.frontier}
    pub(crate) fn clock(&self)->WorldTimeSnapshot{self.clock}
    pub(crate) fn robots(&self)->&[CombinedDynamicRobotRead]{&self.robots}
    pub(crate) fn jetpack(&self)->Option<CombinedDynamicJetpackRead>{self.jetpack}
    fn exact_read(&self,next:&Self)->bool{
        self.frontier==next.frontier&&self.binding==next.binding&&self.clock==next.clock
            &&self.robots.len()==next.robots.len()&&self.robots.iter().zip(&next.robots).all(|(a,b)|a.same_exact(*b))
            &&match (self.jetpack,next.jetpack){(None,None)=>true,(Some(a),Some(b))=>a.same_exact(b),_=>false}
    }
    fn same_roster(&self,next:&Self)->bool{self.robots.len()==next.robots.len()&&self.robots.iter().zip(&next.robots).all(|(a,b)|a.id==b.id&&a.kind==b.kind)}
    fn monotone_owner(&self,next:&Self)->Result<(),WireError>{
        if self.binding.world!=next.binding.world||next.frontier.source<self.frontier.source
            ||next.frontier.frame<self.frontier.frame||self.clock.validate_successor(next.clock).is_err()
            ||match (self.jetpack,next.jetpack){(Some(_),None)=>true,(Some(a),Some(b))=>b.ignition<a.ignition,_=>false}{
            return Err(malformed("combined dynamic owner/clock/readback rolled back"));
        }Ok(())
    }
    /// Reject a changed duplicate and forbid roster replacement on the same
    /// lease. False is an exact duplicate, never a new animation/audio event.
    /// The caller still checks actual current Frost/clock/source on receipt.
    pub(crate) fn accept_same_lease_successor(&self,next:&Self)->Result<bool,WireError>{
        self.monotone_owner(next)?;
        if self.binding!=next.binding||self.frontier.challenge!=next.frontier.challenge||!self.same_roster(next){
            return Err(malformed("foreign combined dynamic topology lease"));
        }
        if self.frontier.frame==next.frontier.frame{
            return if self.exact_read(next){Ok(false)}else{Err(malformed("changed duplicate combined dynamic frame"))};
        }Ok(true)
    }
    /// Retained same-world read across actual rejoin/re-offer only; never
    /// visible readiness. Stable paid IDs may append on a new lease but not
    /// disappear/retype. Require a genuinely newer frame before re-admission
    /// so transient old moving/ignition effects cannot be replayed.
    pub(crate) fn accept_rebound_successor(&self,next:&Self)->Result<(),WireError>{
        self.monotone_owner(next)?;
        let same_binding=self.binding==next.binding;
        if self.binding.peer!=next.binding.peer||same_binding&&next.frontier.challenge.serial<=self.frontier.challenge.serial
            ||!same_binding&&self.binding.session==next.binding.session||next.frontier.frame<=self.frontier.frame
            ||next.robots.len()<self.robots.len()||!self.robots.iter().zip(&next.robots).all(|(a,b)|a.id==b.id&&a.kind==b.kind){
            return Err(malformed("combined dynamic rejoin/roster frontier is not a new successor"));
        }Ok(())
    }
}
fn validate_rows(frame:u64,robots:&[CombinedDynamicRobotRead],jetpack:Option<CombinedDynamicJetpackRead>)->Result<(),WireError>{
    if robots.len()>MAX_HD_COMBINED_DYNAMIC_ROBOTS||frame==0&&(!robots.is_empty()||jetpack.is_some())
        ||robots.windows(2).any(|p|p[0].id>=p[1].id){return Err(malformed("invalid combined dynamic paid robot inventory"));}
    for r in robots{r.validate()?;}
    if let Some(pack)=jetpack{pack.validate()?;}
    Ok(())
}
fn encode_body(clock:WorldTimeSnapshot,robots:&[CombinedDynamicRobotRead],jetpack:Option<CombinedDynamicJetpackRead>)->Vec<u8>{
    let mut out=Vec::with_capacity(BODY_HEADER_BYTES+robots.len()*ROBOT_BYTES);
    out.extend(MAGIC);out.extend(SCHEMA.to_le_bytes());out.extend((robots.len()as u16).to_le_bytes());out.extend([0;4]);
    out.extend(clock.phase_tick.to_le_bytes());out.extend(clock.carry_bits.to_le_bytes());
    match jetpack{Some(p)=>{out.extend([1,0,0,0]);out.extend(p.thrust.to_bits().to_le_bytes());out.extend(p.reserve_s.to_bits().to_le_bytes());out.extend(p.ignition.to_le_bytes());},
        None=>out.extend([0;24])}
    for robot in robots{robot.put(&mut out);}out
}
fn body_stamp(binding:SessionBinding,c:HdCombinedTopologyChallenge,source:u64,frame:u64,payload:&[u8])->u64{
    let mut value=0xcbf2_9ce4_8422_2325u64;
    for b in b"ForestHDCombinedDynamic/v1"{value=(value^u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);}
    for v in [binding.world.epoch,binding.world.profile,binding.peer,binding.session,c.serial,c.source,c.frame,c.industry_revision,c.static_stamp,source,frame]{
        for b in v.to_le_bytes(){value=(value^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);}}
    for b in payload{value=(value^u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);}value
}
fn decode_body(binding:SessionBinding,frontier:HdCombinedDynamicFrontier,body:&[u8])->Result<HdCombinedDynamicFrame,WireError>{
    if body.len()<BODY_HEADER_BYTES||body.len()>BODY_HEADER_BYTES+MAX_HD_COMBINED_DYNAMIC_ROBOTS*ROBOT_BYTES
        ||body[..8]!=MAGIC||body[8..10]!=SCHEMA.to_le_bytes()||body[12..16]!=[0;4]||body[33..36]!=[0;3]{
        return Err(malformed("invalid combined dynamic body header"));
    }
    let count=usize::from(u16::from_le_bytes(body[10..12].try_into().unwrap()));
    if count>MAX_HD_COMBINED_DYNAMIC_ROBOTS||body.len()!=BODY_HEADER_BYTES+count*ROBOT_BYTES{
        return Err(malformed("invalid combined dynamic bounded robot count"));
    }
    if body_stamp(binding,frontier.challenge,frontier.source,frontier.frame,body)!=frontier.stamp{
        return Err(malformed("combined dynamic body stamp differs"));
    }
    let clock=WorldTimeSnapshot{version:1,authority_profile:binding.world.profile,confirmed_frame:frontier.frame,
        phase_tick:at_u64(body,16),carry_bits:at_u64(body,24)};
    let jetpack=match body[32]{0 if body[36..56]==[0;20]=>None,
        1=>Some(CombinedDynamicJetpackRead{thrust:f32::from_bits(u32::from_le_bytes(body[36..40].try_into().unwrap())),
            reserve_s:f64::from_bits(at_u64(body,40)),ignition:at_u64(body,48)}),_=>return Err(malformed("invalid combined dynamic Jetpack tag/absent bytes"))};
    // Fixed-width bounded length checked before allocating any robot rows.
    let mut robots=Vec::with_capacity(count);
    for row in body[BODY_HEADER_BYTES..].chunks_exact(ROBOT_BYTES){robots.push(CombinedDynamicRobotRead::read(row)?);}
    let read=HdCombinedDynamicFrame::new(binding,frontier.challenge,frontier.source,clock,robots,jetpack)?;
    if read.frontier!=frontier{return Err(malformed("combined dynamic exact body/frontier differs"));}Ok(read)
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum HdCombinedDynamicGuestMessage{Ack(HdCombinedDynamicFrontier),Revoke(HdCombinedDynamicFrontier)}
#[derive(Clone,Debug,PartialEq)]
pub(crate) enum HdCombinedDynamicHostMessage{Frame(HdCombinedDynamicFrame),Revoke(HdCombinedDynamicFrontier)}
pub(crate) fn is_hd_combined_dynamic_frame(bytes:&[u8])->bool{
    bytes.len()>=12&&bytes[..8]==FOREST_WIRE_MAGIC&&u32::from_le_bytes(bytes[8..12].try_into().unwrap())==HD_COMBINED_DYNAMIC_WIRE_VERSION
}
/// Fixed role/tag size gate before any body decoder; not socket auth. The
/// registering transport must apply these bounds and route only selected V17.
pub(crate) fn hd_combined_dynamic_frame_size_ok(bytes:&[u8])->bool{
    is_hd_combined_dynamic_frame(bytes)&&match bytes.get(12){
        Some(&GUEST_ROLE)=>bytes.len()==FIXED_BYTES&&matches!(bytes.get(HEADER_LEN).copied(),Some(0|1)),
        Some(&HOST_ROLE)=>match bytes.get(HEADER_LEN).copied(){Some(0)=>(FIXED_BYTES+BODY_HEADER_BYTES..=MAX_HD_COMBINED_DYNAMIC_HOST_BYTES).contains(&bytes.len()),
            Some(1)=>bytes.len()==FIXED_BYTES,_=>false},_=>false,
    }
}
fn encode_raw(binding:SessionBinding,role:u8,tag:u8,frontier:HdCombinedDynamicFrontier,body:Option<Vec<u8>>)->Result<Vec<u8>,WireError>{
    frontier.validate()?;
    match (role,tag,body.is_some()){
        (HOST_ROLE,0,true)|(HOST_ROLE,1,false)|(GUEST_ROLE,0|1,false)=>{},_=>return Err(WireError::UnexpectedPacket),
    }
    let mut bytes=frame(binding,role,&0u8)?;bytes.truncate(HEADER_LEN);
    bytes[8..12].copy_from_slice(&HD_COMBINED_DYNAMIC_WIRE_VERSION.to_le_bytes());
    bytes.push(tag);frontier.put(&mut bytes);if let Some(b)=body{bytes.extend(b);}
    let n=(bytes.len()-HEADER_LEN)as u32;bytes[48..52].copy_from_slice(&n.to_le_bytes());
    if !hd_combined_dynamic_frame_size_ok(&bytes){return Err(WireError::UnexpectedPacket);}Ok(bytes)
}
pub(crate) fn encode_hd_combined_dynamic_host_message(binding:SessionBinding,message:&HdCombinedDynamicHostMessage)->Result<Vec<u8>,WireError>{
    match message{HdCombinedDynamicHostMessage::Frame(f)=>{
        f.binding.ensure_expected(binding)?;
        let body=encode_body(f.clock,&f.robots,f.jetpack);
        if body_stamp(binding,f.frontier.challenge,f.frontier.source,f.frontier.frame,&body)!=f.frontier.stamp{return Err(malformed("combined dynamic source changed"));}
        encode_raw(binding,HOST_ROLE,0,f.frontier,Some(body))},
        HdCombinedDynamicHostMessage::Revoke(f)=>encode_raw(binding,HOST_ROLE,1,*f,None)}
}
pub(crate) fn encode_hd_combined_dynamic_guest_message(binding:SessionBinding,message:HdCombinedDynamicGuestMessage)->Result<Vec<u8>,WireError>{
    match message{HdCombinedDynamicGuestMessage::Ack(f)=>encode_raw(binding,GUEST_ROLE,0,f,None),
        HdCombinedDynamicGuestMessage::Revoke(f)=>encode_raw(binding,GUEST_ROLE,1,f,None)}
}
fn decode_raw(expected:SessionBinding,role:u8,bytes:&[u8])->Result<(u8,HdCombinedDynamicFrontier,&[u8]),WireError>{
    if !hd_combined_dynamic_frame_size_ok(bytes){return Err(WireError::UnexpectedPacket);}
    let(binding,body)=parse_header(bytes,role)?;binding.ensure_expected(expected)?;
    let frontier=HdCombinedDynamicFrontier::read(&body[1..1+FRONTIER_BYTES])?;
    Ok((body[0],frontier,&body[1+FRONTIER_BYTES..]))
}
pub(crate) fn decode_hd_combined_dynamic_host_message(expected:SessionBinding,bytes:&[u8])->Result<HdCombinedDynamicHostMessage,WireError>{
    let(tag,f,body)=decode_raw(expected,HOST_ROLE,bytes)?;
    match tag{0=>Ok(HdCombinedDynamicHostMessage::Frame(decode_body(expected,f,body)?)),
        1 if body.is_empty()=>Ok(HdCombinedDynamicHostMessage::Revoke(f)),_=>Err(WireError::UnexpectedPacket)}
}
pub(crate) fn decode_hd_combined_dynamic_guest_message(expected:SessionBinding,bytes:&[u8])->Result<HdCombinedDynamicGuestMessage,WireError>{
    let(tag,f,body)=decode_raw(expected,GUEST_ROLE,bytes)?;
    if !body.is_empty(){return Err(WireError::UnexpectedPacket);}
    match tag{0=>Ok(HdCombinedDynamicGuestMessage::Ack(f)),1=>Ok(HdCombinedDynamicGuestMessage::Revoke(f)),_=>Err(WireError::UnexpectedPacket)}
}
