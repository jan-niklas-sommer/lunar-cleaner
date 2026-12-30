//! V17 mandatory combined static geometry handshake (wire only).
//! Same reliable authenticated Forest socket; no payment, movement, native
//! root or readiness authority. Existing FRINDVW1 body stays byte-exact.
//! Dynamic robot presence is explicit, never equivalent to static clearance.
use super::*;

pub(crate) const HD_COMBINED_TOPOLOGY_WIRE_VERSION:u32=17;
const MAGIC:[u8;8]=*b"FRHDCST1";
const SCHEMA:u16=1;
const CHALLENGE_BYTES:usize=5*8;
const FIXED_BYTES:usize=HEADER_LEN+1+CHALLENGE_BYTES;
const BODY_HEADER:usize=56;
const MAX_STATION_TERMS_BYTES:usize=128*1024;
pub(crate) const MAX_HD_COMBINED_TOPOLOGY_HOST_BYTES:usize=FIXED_BYTES+BODY_HEADER+MAX_INDUSTRY_VIEW_BODY_BYTES;
pub(crate) const MAX_HD_COMBINED_TOPOLOGY_GUEST_BYTES:usize=FIXED_BYTES;

/// Actual station-stage domain maps to these explicit wire tags in the
/// later canonical owner adapter. The codec alone cannot prove a paid stage.
#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd)]
pub(crate) enum CombinedStationStage{Base,Workshop,Hangar}
impl CombinedStationStage{
    fn tag(self)->u8{match self{Self::Base=>0,Self::Workshop=>1,Self::Hangar=>2}}
    fn from_tag(tag:u8)->Result<Self,WireError>{match tag{0=>Ok(Self::Base),1=>Ok(Self::Workshop),2=>Ok(Self::Hangar),_=>Err(malformed("unknown combined station stage"))}}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct CombinedStationPaidFrontier{pub source:u64,pub frame:u64}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct CombinedStationRead{
    pub terms_stamp:u64,pub fleet_model_tag:u64,pub stage:CombinedStationStage,pub paid:Option<CombinedStationPaidFrontier>,
}
impl CombinedStationRead{
    fn validate(self,source:u64,frame:u64)->Result<(),WireError>{
        if self.terms_stamp==0||self.fleet_model_tag==0{return Err(malformed("invalid original station terms/model tag"));}
        match (self.stage,self.paid){
            (CombinedStationStage::Base,None)=>Ok(()),
            (CombinedStationStage::Workshop|CombinedStationStage::Hangar,Some(p)) if p.frame>0&&p.source<=source&&p.frame<=frame=>Ok(()),
            _=>Err(malformed("foreign or absent paid station stage frontier")),
        }
    }
}
/// Stable bounded wire comparison/diagnostic only. The actual typed owner
/// must independently compare the exact frozen terms/profile, not trust a
/// stamp as identity, proof of purchase or proof of loaded geometry.
pub(crate) fn hd_combined_station_terms_stamp(bytes:&[u8])->Result<u64,WireError>{
    if bytes.is_empty()||bytes.len()>MAX_STATION_TERMS_BYTES{return Err(malformed("invalid bounded station terms"));}
    let stamp=b"ForestHDCombinedStationTerms/v1".iter().chain(bytes).fold(0xcbf2_9ce4_8422_2325,|h,&v|(h^u64::from(v)).wrapping_mul(0x0000_0100_0000_01b3));
    if stamp==0{return Err(malformed("zero station terms stamp"));}Ok(stamp)
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct HdCombinedTopologyChallenge{
    pub serial:u64,pub source:u64,pub frame:u64,pub industry_revision:u64,pub static_stamp:u64,
}
impl HdCombinedTopologyChallenge{
    fn validate(self)->Result<(),WireError>{
        if self.serial==0||self.static_stamp==0||self.frame==0&&(self.source!=0||self.industry_revision!=0){
            return Err(malformed("invalid combined topology challenge frontier"));
        }Ok(())
    }
    fn put(self,bytes:&mut Vec<u8>){for v in [self.serial,self.source,self.frame,self.industry_revision,self.static_stamp]{bytes.extend(v.to_le_bytes());}}
    fn read(bytes:&[u8])->Result<Self,WireError>{
        if bytes.len()<CHALLENGE_BYTES{return Err(malformed("truncated combined topology challenge"));}
        let at=|i:usize|u64::from_le_bytes(bytes[i..i+8].try_into().unwrap());
        let c=Self{serial:at(0),source:at(8),frame:at(16),industry_revision:at(24),static_stamp:at(32)};
        c.validate()?;Ok(c)
    }
}
/// Actual authenticated bounded wire offer, not native collider readiness.
/// FRINDVW1's real typed checksum/catalogue/rows remain domain-sealed by
/// IndustryView. A nonzero robot count demands a separate current dynamic
/// proof before *any* combined grant, regardless of the static stage.
pub(crate) struct HdCombinedTopologyOffer{
    binding:SessionBinding,challenge:HdCombinedTopologyChallenge,station:CombinedStationRead,robots:u16,industry:Vec<u8>,
}
impl HdCombinedTopologyOffer{
    pub(crate) fn binding(&self)->SessionBinding{self.binding}
    pub(crate) fn challenge(&self)->HdCombinedTopologyChallenge{self.challenge}
    pub(crate) fn station(&self)->CombinedStationRead{self.station}
    pub(crate) fn robot_count(&self)->u16{self.robots}
    pub(crate) fn requires_dynamic_robot_proof(&self)->bool{self.robots!=0}
    pub(crate) fn industry_body(&self)->&[u8]{&self.industry}
    /// Only the decoded header. The canonical combined owner must require
    /// its separately frozen generator terms and the typed matching read.
    pub(crate) fn generator_selected(&self)->bool{industry_view_body_version(&self.industry)==Some(2)}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum HdCombinedTopologyGuestMessage{Ack(HdCombinedTopologyChallenge),Revoke(HdCombinedTopologyChallenge)}
pub(crate) enum HdCombinedTopologyHostMessage{Offer(HdCombinedTopologyOffer),Grant(HdCombinedTopologyChallenge),Revoke(HdCombinedTopologyChallenge)}

pub(crate) fn is_hd_combined_topology_frame(bytes:&[u8])->bool{
    bytes.len()>=12&&bytes[..8]==FOREST_WIRE_MAGIC&&u32::from_le_bytes(bytes[8..12].try_into().unwrap())==HD_COMBINED_TOPOLOGY_WIRE_VERSION
}
/// Fixed role/tag bounds before any inner allocation. It is not auth.
pub(crate) fn hd_combined_topology_frame_size_ok(bytes:&[u8])->bool{
    is_hd_combined_topology_frame(bytes)&&match bytes.get(12){
        Some(&GUEST_ROLE)=>bytes.len()==FIXED_BYTES&&matches!(bytes.get(HEADER_LEN).copied(),Some(0|1)),
        Some(&HOST_ROLE)=>match bytes.get(HEADER_LEN).copied(){
            Some(0)=>(FIXED_BYTES+BODY_HEADER+80..=MAX_HD_COMBINED_TOPOLOGY_HOST_BYTES).contains(&bytes.len()),
            Some(1|2)=>bytes.len()==FIXED_BYTES,
            _=>false,
        },
        _=>false,
    }
}
/// Reuse exact bounded FRINDVW1 or separately selected FRINDVW2 raw
/// header/counts/source/frame validation. Unlike V15 this checks and
/// exposes the actual dynamic count without stripping rows or either
/// generator link. Typed checksum/frozen terms/paid/native geometry are
/// still mandatory; this step cannot select a generator profile.
fn industry_frontier(binding:SessionBinding,challenge:HdCombinedTopologyChallenge,industry:&[u8])->Result<u16,WireError>{
    let(source,frame)=industry_view_body_frontier(binding,industry)?;
    let revision=u64::from_le_bytes(industry[52..60].try_into().unwrap());
    if (source,frame,revision)!=(challenge.source,challenge.frame,challenge.industry_revision){
        return Err(malformed("foreign combined nested industry frontier"));
    }
    let robots=u16::from_le_bytes(industry[68..70].try_into().unwrap());
    if robots>64{return Err(malformed("oversized combined dynamic robot rows"));}
    Ok(robots)
}
fn encode_body(binding:SessionBinding,c:HdCombinedTopologyChallenge,station:CombinedStationRead,industry:Vec<u8>)->Result<Vec<u8>,WireError>{
    c.validate()?;station.validate(c.source,c.frame)?;
    let robots=industry_frontier(binding,c,&industry)?;
    let mut body=Vec::with_capacity(BODY_HEADER+industry.len());
    body.extend(MAGIC);body.extend(SCHEMA.to_le_bytes());body.extend(0u16.to_le_bytes());
    body.extend(station.terms_stamp.to_le_bytes());body.extend(station.fleet_model_tag.to_le_bytes());
    body.push(station.stage.tag());body.extend([0;3]);
    let paid=station.paid.unwrap_or(CombinedStationPaidFrontier{source:0,frame:0});
    body.extend(paid.source.to_le_bytes());body.extend(paid.frame.to_le_bytes());
    body.extend((industry.len() as u32).to_le_bytes());body.extend(robots.to_le_bytes());body.extend(0u16.to_le_bytes());
    if body.len()!=BODY_HEADER{return Err(malformed("combined station header length"));}
    body.extend(industry);Ok(body)
}
fn decode_body(binding:SessionBinding,c:HdCombinedTopologyChallenge,body:&[u8])->Result<(CombinedStationRead,u16,&[u8]),WireError>{
    if body.len()<BODY_HEADER+80||body.len()>BODY_HEADER+MAX_INDUSTRY_VIEW_BODY_BYTES||body[..8]!=MAGIC
        ||body[8..10]!=SCHEMA.to_le_bytes()||body[10..12]!=[0;2]||body[29..32]!=[0;3]||body[54..56]!=[0;2]{
        return Err(malformed("invalid combined station body header"));
    }
    let at=|i:usize|u64::from_le_bytes(body[i..i+8].try_into().unwrap());
    let stage=CombinedStationStage::from_tag(body[28])?;
    let paid=CombinedStationPaidFrontier{source:at(32),frame:at(40)};
    let paid=if stage==CombinedStationStage::Base{
        if paid.source!=0||paid.frame!=0{return Err(malformed("invented Base purchase frontier"));}None
    }else{Some(paid)};
    let station=CombinedStationRead{terms_stamp:at(12),fleet_model_tag:at(20),stage,paid};
    station.validate(c.source,c.frame)?;
    let len=u32::from_le_bytes(body[48..52].try_into().unwrap()) as usize;
    let robots=u16::from_le_bytes(body[52..54].try_into().unwrap());
    let industry=&body[BODY_HEADER..];
    if len!=industry.len()||robots!=industry_frontier(binding,c,industry)?{
        return Err(malformed("combined nested industry length or dynamic count differs"));
    }
    Ok((station,robots,industry))
}
fn encode_raw(binding:SessionBinding,role:u8,tag:u8,c:HdCombinedTopologyChallenge,body:Option<Vec<u8>>)->Result<Vec<u8>,WireError>{
    c.validate()?;
    match (role,tag,body.is_some()){
        (HOST_ROLE,0,true)|(HOST_ROLE,1|2,false)|(GUEST_ROLE,0|1,false)=>{},
        _=>return Err(WireError::UnexpectedPacket),
    }
    let mut bytes=frame(binding,role,&0u8)?;bytes.truncate(HEADER_LEN);
    bytes[8..12].copy_from_slice(&HD_COMBINED_TOPOLOGY_WIRE_VERSION.to_le_bytes());
    bytes.push(tag);c.put(&mut bytes);
    if let Some(b)=body{bytes.extend(b);}
    let n=(bytes.len()-HEADER_LEN)as u32;bytes[48..52].copy_from_slice(&n.to_le_bytes());
    if !hd_combined_topology_frame_size_ok(&bytes){return Err(WireError::UnexpectedPacket);}Ok(bytes)
}
pub(crate) fn encode_hd_combined_topology_offer(binding:SessionBinding,c:HdCombinedTopologyChallenge,station:CombinedStationRead,industry:Vec<u8>)->Result<Vec<u8>,WireError>{
    let body=encode_body(binding,c,station,industry)?;encode_raw(binding,HOST_ROLE,0,c,Some(body))
}
pub(crate) fn encode_hd_combined_topology_host_message(binding:SessionBinding,message:HdCombinedTopologyHostMessage)->Result<Vec<u8>,WireError>{
    match message{
        HdCombinedTopologyHostMessage::Grant(c)=>encode_raw(binding,HOST_ROLE,1,c,None),
        HdCombinedTopologyHostMessage::Revoke(c)=>encode_raw(binding,HOST_ROLE,2,c,None),
        HdCombinedTopologyHostMessage::Offer(_)=>Err(WireError::UnexpectedPacket),
    }
}
pub(crate) fn encode_hd_combined_topology_guest_message(binding:SessionBinding,message:HdCombinedTopologyGuestMessage)->Result<Vec<u8>,WireError>{
    match message{
        HdCombinedTopologyGuestMessage::Ack(c)=>encode_raw(binding,GUEST_ROLE,0,c,None),
        HdCombinedTopologyGuestMessage::Revoke(c)=>encode_raw(binding,GUEST_ROLE,1,c,None),
    }
}
fn decode_raw(expected:SessionBinding,role:u8,bytes:&[u8])->Result<(u8,HdCombinedTopologyChallenge,&[u8]),WireError>{
    if !hd_combined_topology_frame_size_ok(bytes){return Err(WireError::UnexpectedPacket);}
    let(binding,body)=parse_header(bytes,role)?;binding.ensure_expected(expected)?;
    let c=HdCombinedTopologyChallenge::read(&body[1..])?;
    Ok((body[0],c,&body[1+CHALLENGE_BYTES..]))
}
pub(crate) fn decode_hd_combined_topology_host_message(expected:SessionBinding,bytes:&[u8])->Result<HdCombinedTopologyHostMessage,WireError>{
    let(tag,c,body)=decode_raw(expected,HOST_ROLE,bytes)?;
    match tag{
        0=>{let(station,robots,industry)=decode_body(expected,c,body)?;
            Ok(HdCombinedTopologyHostMessage::Offer(HdCombinedTopologyOffer{binding:expected,challenge:c,station,robots,industry:industry.to_vec()}))},
        1 if body.is_empty()=>Ok(HdCombinedTopologyHostMessage::Grant(c)),
        2 if body.is_empty()=>Ok(HdCombinedTopologyHostMessage::Revoke(c)),
        _=>Err(WireError::UnexpectedPacket),
    }
}
pub(crate) fn decode_hd_combined_topology_guest_message(expected:SessionBinding,bytes:&[u8])->Result<HdCombinedTopologyGuestMessage,WireError>{
    let(tag,c,body)=decode_raw(expected,GUEST_ROLE,bytes)?;
    if !body.is_empty(){return Err(WireError::UnexpectedPacket);}
    match tag{0=>Ok(HdCombinedTopologyGuestMessage::Ack(c)),1=>Ok(HdCombinedTopologyGuestMessage::Revoke(c)),_=>Err(WireError::UnexpectedPacket)}
}

/// Distinct V23 reliable paid-topology quiesce/ack lane. This cannot select a
/// V19+ role; selected endpoints must independently gate it by frozen terms.
/// Both directions bind the exact old granted V17 challenge and a fresh
/// monotone mutation serial. The Guest ACK is NOT a paid-command grant.
pub(crate) const HD_COMBINED_QUIESCE_WIRE_VERSION:u32=23;
pub(crate) const HD_COMBINED_QUIESCE_BYTES:usize=HEADER_LEN+CHALLENGE_BYTES+8;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct HdCombinedQuiesce{pub challenge:HdCombinedTopologyChallenge,pub serial:u64}
pub(crate) fn is_hd_combined_quiesce_frame(bytes:&[u8])->bool{
    bytes.len()>=12&&bytes[..8]==FOREST_WIRE_MAGIC&&u32::from_le_bytes(bytes[8..12].try_into().unwrap())==HD_COMBINED_QUIESCE_WIRE_VERSION
}
pub(crate) fn hd_combined_quiesce_frame_size_ok(bytes:&[u8])->bool{
    is_hd_combined_quiesce_frame(bytes)&&bytes.len()==HD_COMBINED_QUIESCE_BYTES&&matches!(bytes.get(12).copied(),Some(HOST_ROLE|GUEST_ROLE))
}
fn encode_quiesce(binding:SessionBinding,role:u8,q:HdCombinedQuiesce)->Result<Vec<u8>,WireError>{
    q.challenge.validate()?;if q.serial==0{return Err(malformed("zero mutation serial"));}
    let mut bytes=frame(binding,role,&0u8)?;bytes.truncate(HEADER_LEN);
    bytes[8..12].copy_from_slice(&HD_COMBINED_QUIESCE_WIRE_VERSION.to_le_bytes());
    q.challenge.put(&mut bytes);bytes.extend(q.serial.to_le_bytes());
    bytes[48..52].copy_from_slice(&((CHALLENGE_BYTES+8)as u32).to_le_bytes());
    if !hd_combined_quiesce_frame_size_ok(&bytes){return Err(WireError::UnexpectedPacket);}Ok(bytes)
}
fn decode_quiesce(expected:SessionBinding,role:u8,bytes:&[u8])->Result<HdCombinedQuiesce,WireError>{
    if !hd_combined_quiesce_frame_size_ok(bytes){return Err(WireError::UnexpectedPacket);}
    let(binding,body)=parse_header(bytes,role)?;binding.ensure_expected(expected)?;
    let challenge=HdCombinedTopologyChallenge::read(body)?;let serial=u64::from_le_bytes(body[CHALLENGE_BYTES..].try_into().unwrap());
    if serial==0{return Err(malformed("zero mutation serial"));}Ok(HdCombinedQuiesce{challenge,serial})
}
pub(crate) fn encode_hd_combined_quiesce_request(binding:SessionBinding,q:HdCombinedQuiesce)->Result<Vec<u8>,WireError>{encode_quiesce(binding,HOST_ROLE,q)}
pub(crate) fn encode_hd_combined_quiesce_ack(binding:SessionBinding,q:HdCombinedQuiesce)->Result<Vec<u8>,WireError>{encode_quiesce(binding,GUEST_ROLE,q)}
pub(crate) fn decode_hd_combined_quiesce_request(binding:SessionBinding,bytes:&[u8])->Result<HdCombinedQuiesce,WireError>{decode_quiesce(binding,HOST_ROLE,bytes)}
pub(crate) fn decode_hd_combined_quiesce_ack(binding:SessionBinding,bytes:&[u8])->Result<HdCombinedQuiesce,WireError>{decode_quiesce(binding,GUEST_ROLE,bytes)}

#[cfg(test)]
mod tests{
    use super::*;
    // Synthetic raw-envelope fixture only, NOT an actual typed IndustryView
    // or a native/paid-source proof. The latter is validated by its owner.
    fn industry(body:SessionBinding,c:HdCombinedTopologyChallenge,robots:u16)->Vec<u8>{
        let mut b=vec![0;80+usize::from(robots)*52];
        b[..8].copy_from_slice(b"FRINDVW1");b[8..10].copy_from_slice(&1u16.to_le_bytes());
        b[12..20].copy_from_slice(&body.world.epoch.to_le_bytes());b[20..28].copy_from_slice(&body.world.profile.to_le_bytes());
        b[36..44].copy_from_slice(&c.source.to_le_bytes());b[44..52].copy_from_slice(&c.frame.to_le_bytes());
        b[52..60].copy_from_slice(&c.industry_revision.to_le_bytes());b[68..70].copy_from_slice(&robots.to_le_bytes());b
    }
    #[test]
    fn quiesce_wire_exact_old_challenge_binding_and_direction(){
        let binding=SessionBinding::new(WorldIdentity{epoch:3,profile:7},2,1).unwrap();
        let other=SessionBinding::new(binding.world,2,2).unwrap();
        let q=HdCombinedQuiesce{serial:9,challenge:HdCombinedTopologyChallenge{serial:2,source:8,frame:13,industry_revision:1,static_stamp:97}};
        let request=encode_hd_combined_quiesce_request(binding,q).unwrap();assert_eq!(request.len(),HD_COMBINED_QUIESCE_BYTES);
        assert_eq!(decode_hd_combined_quiesce_request(binding,&request).unwrap(),q);
        assert!(decode_hd_combined_quiesce_ack(binding,&request).is_err());assert!(decode_hd_combined_quiesce_request(other,&request).is_err());
        assert!(decode_hd_combined_topology_host_message(binding,&request).is_err());
        let ack=encode_hd_combined_quiesce_ack(binding,q).unwrap();assert_eq!(decode_hd_combined_quiesce_ack(binding,&ack).unwrap(),q);
        assert!(encode_hd_combined_quiesce_ack(binding,HdCombinedQuiesce{serial:0,..q}).is_err());
    }
    #[test]
    fn combined_wire_exact_binding_paid_stage_and_dynamic_count(){
        let binding=SessionBinding::new(WorldIdentity{epoch:3,profile:7},2,1).unwrap();
        let other=SessionBinding::new(binding.world,2,2).unwrap();
        let c=HdCombinedTopologyChallenge{serial:1,source:8,frame:13,industry_revision:0,static_stamp:97};
        let station=CombinedStationRead{terms_stamp:13,fleet_model_tag:17,stage:CombinedStationStage::Workshop,
            paid:Some(CombinedStationPaidFrontier{source:6,frame:11})};
        let raw=industry(binding,c,1);
        let frame=encode_hd_combined_topology_offer(binding,c,station,raw.clone()).unwrap();
        assert!(hd_combined_topology_frame_size_ok(&frame)&&!is_industry_topology_frame(&frame));
        assert!(decode_host(binding,&frame).is_err()&&decode_hd_combined_topology_host_message(other,&frame).is_err());
        assert!(matches!(decode_hd_combined_topology_host_message(binding,&frame).unwrap(),HdCombinedTopologyHostMessage::Offer(o)
            if o.binding()==binding&&o.challenge()==c&&o.station()==station&&o.robot_count()==1&&o.requires_dynamic_robot_proof()&&o.industry_body()==raw.as_slice()));
        let mut forged=frame;forged[FIXED_BYTES+52..FIXED_BYTES+54].copy_from_slice(&0u16.to_le_bytes());
        assert!(decode_hd_combined_topology_host_message(binding,&forged).is_err());
        assert!(encode_hd_combined_topology_offer(binding,c,CombinedStationRead{paid:None,..station},raw.clone()).is_err());
        assert!(encode_hd_combined_topology_offer(binding,c,CombinedStationRead{stage:CombinedStationStage::Base,..station},raw).is_err());
        let ack=encode_hd_combined_topology_guest_message(binding,HdCombinedTopologyGuestMessage::Ack(c)).unwrap();
        assert_eq!(decode_hd_combined_topology_guest_message(binding,&ack).unwrap(),HdCombinedTopologyGuestMessage::Ack(c));
        assert!(decode_guest(binding,&ack).is_err()&&decode_hd_combined_topology_host_message(binding,&ack).is_err());
    }
}
