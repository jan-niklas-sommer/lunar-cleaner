//! V15 mandatory structural offer/ACK/grant/revoke over the SAME existing
//! authenticated reliable Forest socket. FRINDVW1 body reused verbatim;
//! no second industry model, new queue, spend/activation or optional
//! presentation-as-collider permission. Native exact proof remains caller-owned.
use super::*;

pub(crate) const INDUSTRY_TOPOLOGY_WIRE_VERSION:u32=15;
const CHALLENGE_BYTES:usize=5*8;
const FIXED_BYTES:usize=HEADER_LEN+1+CHALLENGE_BYTES;
pub(crate) const MAX_INDUSTRY_TOPOLOGY_HOST_BYTES:usize=FIXED_BYTES+MAX_INDUSTRY_VIEW_BODY_BYTES;
pub(crate) const MAX_INDUSTRY_TOPOLOGY_GUEST_BYTES:usize=FIXED_BYTES;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct IndustryTopologyChallenge{
    pub serial:u64,pub source:u64,pub frame:u64,pub revision:u64,pub stamp:u64,
}
impl IndustryTopologyChallenge{
    fn validate(self)->Result<(),WireError>{
        if self.serial==0{return Err(malformed("zero industry topology offer serial"));}
        Ok(())
    }
    fn put(self,bytes:&mut Vec<u8>){
        for v in [self.serial,self.source,self.frame,self.revision,self.stamp]{bytes.extend(v.to_le_bytes());}
    }
    fn read(bytes:&[u8])->Result<Self,WireError>{
        if bytes.len()<CHALLENGE_BYTES{return Err(malformed("truncated industry topology challenge"));}
        let at=|i:usize|u64::from_le_bytes(bytes[i..i+8].try_into().unwrap());
        let c=Self{serial:at(0),source:at(8),frame:at(16),revision:at(24),stamp:at(32)};
        c.validate()?;Ok(c)
    }
}
/// Raw bounded authentic offer. A typed domain consumer must still verify
/// FRINDVW1 checksum, independent frozen terms and exact structural rows;
/// no collider/scene/authorization can be extracted from envelope alone.
pub(crate) struct IndustryTopologyOffer{
    binding:SessionBinding,challenge:IndustryTopologyChallenge,body:Vec<u8>,
}
impl IndustryTopologyOffer{
    pub(crate) fn binding(&self)->SessionBinding{self.binding}
    pub(crate) fn challenge(&self)->IndustryTopologyChallenge{self.challenge}
    pub(crate) fn body(&self)->&[u8]{&self.body}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum IndustryTopologyGuestMessage{Ack(IndustryTopologyChallenge),Revoke(IndustryTopologyChallenge)}
pub(crate) enum IndustryTopologyHostMessage{Offer(IndustryTopologyOffer),Grant(IndustryTopologyChallenge),Revoke(IndustryTopologyChallenge)}

/// Worker routing/size only; actual complete auth header and exact body
/// are checked below before allocating any inner vector.
pub(crate) fn is_industry_topology_frame(bytes:&[u8])->bool{
    bytes.len()>=12&&bytes[..8]==FOREST_WIRE_MAGIC
        &&u32::from_le_bytes(bytes[8..12].try_into().unwrap())==INDUSTRY_TOPOLOGY_WIRE_VERSION
}
pub(crate) fn industry_topology_frame_size_ok(bytes:&[u8])->bool{
    is_industry_topology_frame(bytes)&&match bytes.get(12){
        Some(&GUEST_ROLE)=>bytes.len()==FIXED_BYTES&&matches!(bytes.get(HEADER_LEN).copied(),Some(0|1)),
        Some(&HOST_ROLE)=>match bytes.get(HEADER_LEN).copied(){
            Some(0)=>(FIXED_BYTES+80..=MAX_INDUSTRY_TOPOLOGY_HOST_BYTES).contains(&bytes.len()),
            Some(1|2)=>bytes.len()==FIXED_BYTES,
            _=>false,
        },
        _=>false,
    }
}
/// Reuse raw fixed FRINDVW1 preflight. Full independent typed validation
/// stays in actual native industry consumer; digest is not equality proof.
pub(crate) fn industry_topology_body_frontier(binding:SessionBinding,body:&[u8])->Result<(u64,u64,u64),WireError>{
    let(source,frame)=industry_view_body_frontier(binding,body)?;
    // Historical V15 is strictly FRINDVW1 even if the new raw optional/
    // combined preflight can route a differently selected generator body.
    if industry_view_body_version(body)!=Some(1){return Err(malformed("V15 rejects selected generator body"));}
    let revision=u64::from_le_bytes(body[52..60].try_into().unwrap());
    // An actual paid robot is NOT an empty static topology. Refuse before
    // body clone/typed row parsing until network robot authority exists.
    if u16::from_le_bytes(body[68..70].try_into().unwrap())!=0{
        return Err(malformed("paid remote robot topology unsupported"));
    }
    Ok((source,frame,revision))
}
fn encode_raw(binding:SessionBinding,role:u8,tag:u8,challenge:IndustryTopologyChallenge,body:Option<Vec<u8>>)->Result<Vec<u8>,WireError>{
    challenge.validate()?;
    if let Some(b)=body.as_ref(){
        if role!=HOST_ROLE||tag!=0||industry_topology_body_frontier(binding,b)?!=(challenge.source,challenge.frame,challenge.revision){
            return Err(malformed("foreign industry topology offer frontier"));
        }
    }
    let mut bytes=frame(binding,role,&0u8)?;
    bytes.truncate(HEADER_LEN);
    bytes[8..12].copy_from_slice(&INDUSTRY_TOPOLOGY_WIRE_VERSION.to_le_bytes());
    bytes.push(tag);challenge.put(&mut bytes);
    if let Some(b)=body{bytes.extend(b);}
    let n=(bytes.len()-HEADER_LEN)as u32;
    bytes[48..52].copy_from_slice(&n.to_le_bytes());
    if !industry_topology_frame_size_ok(&bytes){return Err(WireError::UnexpectedPacket);}
    Ok(bytes)
}
pub(crate) fn encode_industry_topology_offer(binding:SessionBinding,challenge:IndustryTopologyChallenge,body:Vec<u8>)->Result<Vec<u8>,WireError>{
    encode_raw(binding,HOST_ROLE,0,challenge,Some(body))
}
pub(crate) fn encode_industry_topology_host_message(binding:SessionBinding,message:IndustryTopologyHostMessage)->Result<Vec<u8>,WireError>{
    match message{
        IndustryTopologyHostMessage::Grant(c)=>encode_raw(binding,HOST_ROLE,1,c,None),
        IndustryTopologyHostMessage::Revoke(c)=>encode_raw(binding,HOST_ROLE,2,c,None),
        IndustryTopologyHostMessage::Offer(_)=>Err(WireError::UnexpectedPacket),
    }
}
pub(crate) fn encode_industry_topology_guest_message(binding:SessionBinding,message:IndustryTopologyGuestMessage)->Result<Vec<u8>,WireError>{
    match message{
        IndustryTopologyGuestMessage::Ack(c)=>encode_raw(binding,GUEST_ROLE,0,c,None),
        IndustryTopologyGuestMessage::Revoke(c)=>encode_raw(binding,GUEST_ROLE,1,c,None),
    }
}
fn decode_raw(expected:SessionBinding,role:u8,bytes:&[u8])->Result<(u8,IndustryTopologyChallenge,&[u8]),WireError>{
    if !industry_topology_frame_size_ok(bytes){return Err(WireError::UnexpectedPacket);}
    let(binding,body)=parse_header(bytes,role)?;binding.ensure_expected(expected)?;
    let tag=body[0];let challenge=IndustryTopologyChallenge::read(&body[1..])?;
    Ok((tag,challenge,&body[1+CHALLENGE_BYTES..]))
}
pub(crate) fn decode_industry_topology_guest_message(expected:SessionBinding,bytes:&[u8])->Result<IndustryTopologyGuestMessage,WireError>{
    let(tag,c,tail)=decode_raw(expected,GUEST_ROLE,bytes)?;
    if !tail.is_empty(){return Err(WireError::UnexpectedPacket);}
    match tag{0=>Ok(IndustryTopologyGuestMessage::Ack(c)),1=>Ok(IndustryTopologyGuestMessage::Revoke(c)),_=>Err(WireError::UnexpectedPacket)}
}
pub(crate) fn decode_industry_topology_host_message(expected:SessionBinding,bytes:&[u8])->Result<IndustryTopologyHostMessage,WireError>{
    let(tag,c,tail)=decode_raw(expected,HOST_ROLE,bytes)?;
    match tag{
        0=>{if industry_topology_body_frontier(expected,tail)?!=(c.source,c.frame,c.revision){
                return Err(malformed("industry topology offer frontier mismatch"));}
            Ok(IndustryTopologyHostMessage::Offer(IndustryTopologyOffer{binding:expected,challenge:c,body:tail.to_vec()}))},
        1 if tail.is_empty()=>Ok(IndustryTopologyHostMessage::Grant(c)),
        2 if tail.is_empty()=>Ok(IndustryTopologyHostMessage::Revoke(c)),
        _=>Err(WireError::UnexpectedPacket),
    }
}
#[cfg(test)]
mod tests{
    #[test]
    fn exact_reliable_challenge_direction_and_body_bounds(){
        use super::*;
        let b=SessionBinding::new(WorldIdentity{epoch:3,profile:7},2,1).unwrap();
        let other=SessionBinding::new(b.world,2,2).unwrap();
        let mut raw=vec![0;80];raw[..8].copy_from_slice(b"FRINDVW1");raw[8..10].copy_from_slice(&1u16.to_le_bytes());
        raw[12..20].copy_from_slice(&3u64.to_le_bytes());raw[20..28].copy_from_slice(&7u64.to_le_bytes());
        raw[36..44].copy_from_slice(&8u64.to_le_bytes());raw[44..52].copy_from_slice(&13u64.to_le_bytes());
        let c=IndustryTopologyChallenge{serial:1,source:8,frame:13,revision:0,stamp:97};
        let offer=encode_industry_topology_offer(b,c,raw.clone()).unwrap();
        assert!(industry_topology_frame_size_ok(&offer)&&!is_industry_view_frame(&offer));
        assert!(decode_host(b,&offer).is_err());
        assert!(decode_industry_topology_host_message(other,&offer).is_err());
        assert!(matches!(decode_industry_topology_host_message(b,&offer).unwrap(),IndustryTopologyHostMessage::Offer(o)
            if o.binding()==b&&o.challenge()==c&&o.body()==raw.as_slice()));
        let ack=encode_industry_topology_guest_message(b,IndustryTopologyGuestMessage::Ack(c)).unwrap();
        assert_eq!(decode_industry_topology_guest_message(b,&ack).unwrap(),IndustryTopologyGuestMessage::Ack(c));
        assert!(decode_guest(b,&ack).is_err()&&decode_industry_topology_host_message(b,&ack).is_err());
        let grant=encode_industry_topology_host_message(b,IndustryTopologyHostMessage::Grant(c)).unwrap();
        assert!(matches!(decode_industry_topology_host_message(b,&grant).unwrap(),IndustryTopologyHostMessage::Grant(v) if v==c));
        assert!(encode_industry_topology_offer(b,IndustryTopologyChallenge{source:9,..c},raw).is_err());
    }
}
