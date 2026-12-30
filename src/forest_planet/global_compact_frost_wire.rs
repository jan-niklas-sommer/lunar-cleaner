//! Explicit V12 compact Frost bootstrap/recovery and authoritative delta
//! frontier. This is a fixed bounded codec, not a network authenticator or
//! another mutable replica/wallet. Legacy V1--11 packet enums stay unchanged.
use super::*;
use super::super::{
    replica::{CompactPaidArea,CompactReplicaMeta,GuestResult,encode_compact_replica,decode_compact_replica},
    thaw::{CompactFrostLimits,FrostCell,FrostFace,FrostTileKey,ThawDelta,FULL_FROST,FROST_VERSION,
        FINE_FROST_VERSION},
};
use std::sync::Arc;

pub(crate) const COMPACT_FROST_WIRE_VERSION:u32=12;
const WELCOME:u8=1;
const SNAPSHOT:u8=2;
const DELTA:u8=3;
const RESUME:u8=4;
const WRAP_BYTES:usize=HEADER_LEN+1+8;
const DELTA_FIXED:usize=98;
const TILE_HEADER:usize=10;
const MAX_DELTA_SCAN_CELLS:usize=4_000_000;
pub(crate) const COMPACT_WIRE_FROST_LIMITS:CompactFrostLimits=CompactFrostLimits{
    clear_runs:1_000_000,mixed_tiles:200_000,mixed_bytes:50*1024*1024,
};

/// Raw routing hint only. The actual explicitly selected transport must
/// provide its authenticated binding, and parse checks all header fields.
pub(crate) fn is_compact_frost_frame(bytes:&[u8])->bool{
    bytes.len()>=12&&bytes[..8]==FOREST_WIRE_MAGIC
        &&u32::from_le_bytes(bytes[8..12].try_into().unwrap())==COMPACT_FROST_WIRE_VERSION
}
/// Header routing only. Each selected decoder still validates role, exact
/// binding, length, checksum and its entire typed payload before mutation.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum CompactHostFrostKind{Welcome,Snapshot,Delta}
pub(crate) fn compact_host_frost_kind(bytes:&[u8])->Option<CompactHostFrostKind>{
    if !is_compact_frost_frame(bytes)||bytes.len()<WRAP_BYTES||bytes[12]!=HOST_ROLE{return None;}
    match bytes[HEADER_LEN]{WELCOME=>Some(CompactHostFrostKind::Welcome),
        SNAPSHOT=>Some(CompactHostFrostKind::Snapshot),DELTA=>Some(CompactHostFrostKind::Delta),_=>None}
}
fn word64(b:&[u8],i:usize)->u64{u64::from_le_bytes(b[i..i+8].try_into().expect("bounded V12 u64"))}
fn word32(b:&[u8],i:usize)->u32{u32::from_le_bytes(b[i..i+4].try_into().expect("bounded V12 u32"))}
fn word16(b:&[u8],i:usize)->u16{u16::from_le_bytes(b[i..i+2].try_into().expect("bounded V12 u16"))}
fn check_sum(bytes:&[u8])->u64{
    b"ForestSurfaceV1/compact-frost-wire-v12".iter().chain(bytes)
        .fold(0xcbf2_9ce4_8422_2325,|h,&b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}
fn role_limit(role:u8)->usize{if role==GUEST_ROLE{MAX_GUEST_WIRE_BYTES}else{MAX_FOREST_WIRE_BYTES}}
fn allowed_kind(role:u8,kind:u8)->bool{
    match role{HOST_ROLE=>matches!(kind,WELCOME|SNAPSHOT|DELTA),GUEST_ROLE=>kind==RESUME,_=>false}
}
/// Reuse the one owned encoded payload, shifting it for the fixed header
/// rather than retaining two complete large compact bootstrap buffers.
fn wrap(binding:SessionBinding,role:u8,kind:u8,mut body:Vec<u8>)->Result<Vec<u8>,WireError>{
    binding.validate()?;
    if !allowed_kind(role,kind){return Err(WireError::UnexpectedPacket);}
    let n=body.len();
    let total=n.checked_add(WRAP_BYTES).ok_or(WireError::Oversize)?;
    if total>role_limit(role){return Err(WireError::Oversize);}
    body.try_reserve_exact(WRAP_BYTES).map_err(|_|WireError::Oversize)?;
    body.resize(total-8,0);
    body.copy_within(0..n,HEADER_LEN+1);
    body[..8].copy_from_slice(&FOREST_WIRE_MAGIC);
    body[8..12].copy_from_slice(&COMPACT_FROST_WIRE_VERSION.to_le_bytes());
    body[12]=role;body[13..16].fill(0);
    body[16..24].copy_from_slice(&binding.world.epoch.to_le_bytes());
    body[24..32].copy_from_slice(&binding.world.profile.to_le_bytes());
    body[32..40].copy_from_slice(&binding.peer.to_le_bytes());
    body[40..48].copy_from_slice(&binding.session.to_le_bytes());
    body[48..52].copy_from_slice(&((n+9)as u32).to_le_bytes());
    body[HEADER_LEN]=kind;
    let checksum=check_sum(&body);
    body.extend(checksum.to_le_bytes());
    Ok(body)
}
fn parse(bytes:&[u8],role:u8)->Result<(SessionBinding,u8,&[u8]),WireError>{
    if bytes.len()>role_limit(role){return Err(WireError::Oversize);}
    if bytes.len()<WRAP_BYTES||bytes[..8]!=FOREST_WIRE_MAGIC{return Err(WireError::ForeignProtocol);}
    if word32(bytes,8)!=COMPACT_FROST_WIRE_VERSION{return Err(WireError::WrongVersion{received:word32(bytes,8)});}
    if bytes[12]!=role{return Err(WireError::WrongDirection);}
    if bytes[13..16]!=[0;3]||word32(bytes,48)as usize!=bytes.len()-HEADER_LEN{
        return Err(malformed("compact wire reserved/length"));
    }
    let kind=bytes[HEADER_LEN];
    if !allowed_kind(role,kind){return Err(WireError::UnexpectedPacket);}
    let end=bytes.len()-8;
    if word64(bytes,end)!=check_sum(&bytes[..end]){return Err(malformed("compact wire checksum"));}
    let binding=SessionBinding::new(WorldIdentity{epoch:word64(bytes,16),profile:word64(bytes,24)},
        word64(bytes,32),word64(bytes,40))?;
    Ok((binding,kind,&bytes[HEADER_LEN+1..end]))
}

fn require_host_recipient(binding:SessionBinding,host:&FrostHost)->Result<(),WireError>{
    binding.validate()?;
    if !host.compact_recipient_matches(binding.world,binding.peer,binding.session){
        return Err(WireError::ForeignSession);
    }
    Ok(())
}
fn encode_bootstrap(binding:SessionBinding,host:&FrostHost,kind:u8,limits:CompactFrostLimits)->Result<Vec<u8>,WireError>{
    require_host_recipient(binding,host)?;
    let payload=encode_compact_replica(host,limits,MAX_FOREST_WIRE_BYTES-WRAP_BYTES)?;
    wrap(binding,HOST_ROLE,kind,payload)
}
pub(crate) fn encode_compact_welcome(binding:SessionBinding,host:&FrostHost,limits:CompactFrostLimits)->Result<Vec<u8>,WireError>{
    encode_bootstrap(binding,host,WELCOME,limits)
}

/// Read-only detached FRCREP payload; consume it into the exact one current
/// Guest. Bootstrap and resync never generate a receipt.
pub(crate) struct CompactReplicaBootstrap{
    binding:SessionBinding,
    meta:CompactReplicaMeta,
    surface:FrostSurface,
}
impl CompactReplicaBootstrap{
    pub(crate) fn binding(&self)->SessionBinding{self.binding}
    pub(crate) fn sequence(&self)->u64{self.meta.sequence}
    pub(crate) fn into_guest(self)->Result<FrostGuest,WireError>{
        Ok(FrostGuest::join_compact(self.meta,self.surface,self.binding.world)?)
    }
    pub(crate) fn resync_guest(self,guest:&mut FrostGuest)->Result<(),WireError>{
        if !guest.compact_world_matches(self.binding.world){return Err(WireError::ForeignWorld);}
        Ok(guest.resync_compact(self.meta,self.surface)?)
    }
}
fn decode_bootstrap(binding:SessionBinding,payload:&[u8],radius:f64,resolution:u32,limits:CompactFrostLimits)
    ->Result<CompactReplicaBootstrap,WireError>{
    let(meta,surface)=decode_compact_replica(payload,binding.world,radius,resolution,limits,MAX_FOREST_WIRE_BYTES-WRAP_BYTES)?;
    if !meta.peers.iter().any(|p|p.peer==binding.peer&&p.session==binding.session){
        return Err(WireError::ForeignSession);
    }
    Ok(CompactReplicaBootstrap{binding,meta,surface})
}
/// Only after authenticating the real host connection with its exact
/// expected ticket world/stable guest role; the fresh session is assigned by
/// the actual authenticated Host and must advance the guest's old binding.
pub(crate) fn decode_compact_welcome(
    expected_world:WorldIdentity,expected_peer:u64,last_session:u64,bytes:&[u8],
    radius:f64,resolution:u32,limits:CompactFrostLimits,
)->Result<CompactReplicaBootstrap,WireError>{
    let(binding,kind,payload)=parse(bytes,HOST_ROLE)?;
    if kind!=WELCOME{return Err(WireError::UnexpectedPacket);}
    if binding.world!=expected_world{return Err(WireError::ForeignWorld);}
    if binding.peer!=expected_peer||binding.session<=last_session{return Err(WireError::ForeignSession);}
    decode_bootstrap(binding,payload,radius,resolution,limits)
}
pub(crate) fn decode_compact_resync_snapshot(
    expected:SessionBinding,bytes:&[u8],radius:f64,resolution:u32,limits:CompactFrostLimits,
)->Result<CompactReplicaBootstrap,WireError>{
    let(binding,kind,payload)=parse(bytes,HOST_ROLE)?;
    binding.ensure_expected(expected)?;
    if kind!=SNAPSHOT{return Err(WireError::UnexpectedPacket);}
    decode_bootstrap(binding,payload,radius,resolution,limits)
}

/// A request never carries thaw/order authority. It is the true currently
/// confirmed guest frontier, used only to ask for a new actual Host snapshot.
pub(crate) struct CompactResumeRequest{
    binding:SessionBinding,
    after_sequence:u64,
    area:CompactPaidArea,
}
impl CompactResumeRequest{
    pub(crate) fn after_sequence(&self)->u64{self.after_sequence}
}
pub(crate) fn encode_compact_resume_request(binding:SessionBinding,guest:&FrostGuest)->Result<Vec<u8>,WireError>{
    if !guest.compact_world_matches(binding.world){return Err(WireError::ForeignWorld);}
    let area=guest.compact_paid_area().ok_or(WireError::ForeignWorld)?;
    let mut body=Vec::with_capacity(24);
    body.extend(guest.sequence().to_le_bytes());body.extend(area.bits().0.to_le_bytes());body.extend(area.bits().1.to_le_bytes());
    wrap(binding,GUEST_ROLE,RESUME,body)
}
pub(crate) fn decode_compact_resume_request(expected:SessionBinding,bytes:&[u8])->Result<CompactResumeRequest,WireError>{
    let(binding,kind,payload)=parse(bytes,GUEST_ROLE)?;
    binding.ensure_expected(expected)?;
    if kind!=RESUME||payload.len()!=24{return Err(WireError::UnexpectedPacket);}
    let area=CompactPaidArea::from_bits((word64(payload,8),word64(payload,16))).map_err(malformed)?;
    let after_sequence=word64(payload,0);
    if after_sequence==0&&!area.same_bits(CompactPaidArea::zero()){
        return Err(malformed("compact zero source requested with nonzero paid frontier"));
    }
    Ok(CompactResumeRequest{binding,after_sequence,area})
}
/// Initial V12 recovery always sends the bounded currently authoritative
/// compact snapshot. No legacy replay missing historic correction bits.
pub(crate) fn encode_compact_resync_snapshot(binding:SessionBinding,host:&FrostHost,request:&CompactResumeRequest,
    limits:CompactFrostLimits)->Result<Vec<u8>,WireError>{
    require_host_recipient(binding,host)?;
    request.binding.ensure_expected(binding)?;
    let current=host.compact_paid_area().ok_or(WireError::ForeignWorld)?;
    if request.after_sequence>host.sequence()||request.area.value()>current.value(){
        return Err(WireError::Replica(ReplicaError::FutureSequence));
    }
    if request.after_sequence==host.sequence()&&!request.area.same_bits(current){
        return Err(malformed("same source, different compact paid frontier"));
    }
    encode_bootstrap(binding,host,SNAPSHOT,limits)
}

#[derive(Clone,Copy)]
struct DeltaHeader{
    sequence:u64,
    accepted:CommandId,
    before:CompactPaidArea,
    after:CompactPaidArea,
    version:u16,
    radius:f64,
    resolution:u32,
    area:f64,
    changed_cells:u64,
    tiles:usize,
}
impl DeltaHeader{
    fn from_actual(delta:&ReplicaDelta,before:CompactPaidArea,after:CompactPaidArea)->Result<Self,WireError>{
        if delta.version!=REPLICA_VERSION||delta.authoritative_area_m2.to_bits()!=after.value().to_bits(){
            return Err(malformed("actual compact delta protocol/paid bits"));
        }
        Ok(Self{sequence:delta.sequence,accepted:delta.accepted,before,after,version:delta.frost.version,
            radius:delta.frost.radius_m,resolution:delta.frost.face_resolution,area:delta.frost.newly_thawed_m2,
            changed_cells:delta.frost.changed_cells,tiles:delta.frost.changed_tiles.len()})
    }
    fn parse(payload:&[u8])->Result<(Self,&[u8]),WireError>{
        if payload.len()<DELTA_FIXED{return Err(malformed("truncated compact delta header"));}
        let h=Self{sequence:word64(payload,0),accepted:CommandId{peer:word64(payload,8),
                session:word64(payload,16),sequence:word64(payload,24)},
            before:CompactPaidArea::from_bits((word64(payload,32),word64(payload,40))).map_err(malformed)?,
            after:CompactPaidArea::from_bits((word64(payload,48),word64(payload,56))).map_err(malformed)?,
            version:word16(payload,64),radius:f64::from_bits(word64(payload,66)),
            resolution:word32(payload,74),area:f64::from_bits(word64(payload,78)),
            changed_cells:word64(payload,86),tiles:word32(payload,94)as usize};
        Ok((h,&payload[DELTA_FIXED..]))
    }
    fn write(self,out:&mut Vec<u8>){
        for v in [self.sequence,self.accepted.peer,self.accepted.session,self.accepted.sequence,
            self.before.bits().0,self.before.bits().1,self.after.bits().0,self.after.bits().1]{out.extend(v.to_le_bytes());}
        out.extend(self.version.to_le_bytes());out.extend(self.radius.to_bits().to_le_bytes());
        out.extend(self.resolution.to_le_bytes());out.extend(self.area.to_bits().to_le_bytes());
        out.extend(self.changed_cells.to_le_bytes());out.extend((self.tiles as u32).to_le_bytes());
    }
    fn validate(self,surface:&FrostSurface)->Result<(),WireError>{
        let edge=surface.tile_edge();
        let version=if surface.face_resolution()>8192{FINE_FROST_VERSION}else{FROST_VERSION};
        if !surface.is_compact()||self.version!=version||self.radius.to_bits()!=surface.radius_m().to_bits()
            ||self.resolution!=surface.face_resolution(){return Err(WireError::ForeignWorld);}
        if self.tiles>MAX_DELTA_TILES{return Err(WireError::Oversize);}
        let max_cells=self.tiles as u64*u64::from(edge)*u64::from(edge);
        let cell_edge=2.*self.radius/f64::from(self.resolution);
        let epsilon=(self.area.abs()*2e-12).max(1e-10);
        if self.sequence==0||self.accepted.peer==0||self.accepted.session==0
            ||self.accepted.sequence==0||self.accepted.sequence>self.sequence
            ||!self.area.is_finite()||self.area<0.||(self.area==0.&&self.area.to_bits()!=0)
            ||(self.area==0.)!=(self.tiles==0)||(self.changed_cells==0)!=(self.tiles==0)
            ||self.changed_cells>max_cells||self.area>self.changed_cells as f64*cell_edge*cell_edge+epsilon
            ||self.after.value()>surface.total_area_m2()*(1.+1e-8)
            ||!self.before.after_receipt(self.area).map_err(malformed)?.same_bits(self.after){
            return Err(malformed("compact cumulative receipt frontier/shape mismatch"));
        }
        Ok(())
    }
}
fn face_byte(f:FrostFace)->u8{match f{FrostFace::PosX=>0,FrostFace::NegX=>1,FrostFace::PosY=>2,
    FrostFace::NegY=>3,FrostFace::PosZ=>4,FrostFace::NegZ=>5}}
fn parse_face(v:u8)->Result<FrostFace,WireError>{
    match v{0=>Ok(FrostFace::PosX),1=>Ok(FrostFace::NegX),2=>Ok(FrostFace::PosY),3=>Ok(FrostFace::NegY),
        4=>Ok(FrostFace::PosZ),5=>Ok(FrostFace::NegZ),_=>Err(malformed("invalid compact delta face"))}
}
#[derive(Clone,Copy)]
struct RawTile<'a>{key:FrostTileKey,values:Option<&'a[u8]>}
impl RawTile<'_>{
    fn scalar(self,i:usize)->u8{self.values.map_or(0,|v|v[i])}
}
fn next_raw<'a>(rows:&mut &'a[u8],side:u32,edge:u32,previous:&mut Option<FrostTileKey>)->Result<RawTile<'a>,WireError>{
    let frame=*rows;
    if frame.len()<TILE_HEADER{return Err(malformed("truncated compact delta row"));}
    let key=FrostTileKey{face:parse_face(frame[0])?,x:word32(frame,1),y:word32(frame,5)};
    if key.x>=side||key.y>=side||(*previous).is_some_and(|p|p>=key){
        return Err(malformed("compact delta row order/raster"));
    }
    *previous=Some(key);
    let (values,len)=match frame[9]{
        0=>(None,TILE_HEADER),
        1=>{
            let n=TILE_HEADER+(edge*edge)as usize;
            if frame.len()<n{return Err(malformed("truncated compact mixed scalars"));}
            let v=&frame[TILE_HEADER..n];
            if v.iter().all(|&b|b==0)||v.iter().all(|&b|b==FULL_FROST){
                return Err(malformed("noncanonical compact mixed state"));
            }
            (Some(v),n)
        }
        _=>return Err(malformed("compact delta row tag")),
    };
    *rows=&frame[len..];
    Ok(RawTile{key,values})
}
/// Validate all untrusted variable row lengths/tags/order first. Fixed
/// mixed scalar lengths follow the actual already selected raster.
fn preflight_rows(h:DeltaHeader,mut rows:&[u8],surface:&FrostSurface)->Result<(),WireError>{
    let edge=surface.tile_edge();let side=h.resolution/edge;let mut previous=None;
    for _ in 0..h.tiles{next_raw(&mut rows,side,edge,&mut previous)?;}
    if !rows.is_empty(){return Err(malformed("trailing compact delta rows"));}
    Ok(())
}
/// Independently check the actual current guest preimages before mutation.
/// The whole untouched tile analytic shortcut is exact; only genuinely
/// mixed/partial cells use bounded canonical per-cell area. No snapshot
/// clone, second mutable mask or payout. Numeric allowance follows E248
/// quadrilateral/summation error, not an arbitrary extra paid percentage.
fn validate_physical_delta(h:DeltaHeader,mut rows:&[u8],surface:&FrostSurface)->Result<(),WireError>{
    let edge=surface.tile_edge();let side=h.resolution/edge;let mut previous=None;
    let mut changed=0u64;let mut sum=0f64;let mut correction=0f64;let mut scanned=0usize;
    let mut add=|value:f64|{let adjusted=value-correction;let next=sum+adjusted;correction=(next-sum)-adjusted;sum=next;};
    for _ in 0..h.tiles{
        let row=next_raw(&mut rows,side,edge,&mut previous)?;
        let prior=surface.tile_state(row.key).ok_or(WireError::ForeignWorld)?;
        if prior.is_none()&&row.values.is_none(){
            changed+=u64::from(edge)*u64::from(edge);
            add(surface.tile_area_m2(row.key).ok_or(WireError::ForeignWorld)?);
            continue;
        }
        scanned=scanned.checked_add((edge*edge)as usize).ok_or(WireError::Oversize)?;
        if scanned>MAX_DELTA_SCAN_CELLS{return Err(WireError::Oversize);}
        let before_row=changed;
        for y in 0..edge{for x in 0..edge{
            let i=(y*edge+x)as usize;
            let old=match prior{None=>FULL_FROST,Some(FrostTileState::Clear)=>0,Some(FrostTileState::Mixed(v))=>v[i]};
            let new=row.scalar(i);
            if new>old{return Err(malformed("compact delta cannot refreeze actual guest scalar"));}
            if new<old{
                let cell=FrostCell{face:row.key.face,x:row.key.x*edge+x,y:row.key.y*edge+y};
                let a=surface.cell_area_m2(cell).ok_or(WireError::ForeignWorld)?;
                changed+=1;add(a*f64::from(old-new)/f64::from(FULL_FROST));
            }
        }}
        if changed==before_row{return Err(malformed("compact positive delta contains unchanged tile"));}
    }
    drop(add);
    let epsilon=h.changed_cells as f64*h.radius*h.radius*f64::EPSILON*8.;
    let allowance=(2e-8+sum.abs().max(h.area.abs())*1e-10).max(epsilon);
    if changed!=h.changed_cells||!sum.is_finite()||(sum-h.area).abs()>allowance{
        return Err(malformed("compact delta differs from actual prior scalar receipt"));
    }
    Ok(())
}
fn materialize_delta(h:DeltaHeader,mut rows:&[u8],binding:SessionBinding,surface:&FrostSurface)
    ->Result<ReplicaDelta,WireError>{
    let edge=surface.tile_edge();let side=h.resolution/edge;let mut previous=None;
    let mut tiles=Vec::new();tiles.try_reserve_exact(h.tiles).map_err(|_|WireError::Oversize)?;
    for _ in 0..h.tiles{
        let row=next_raw(&mut rows,side,edge,&mut previous)?;
        tiles.push(FrostTileSnapshot{key:row.key,state:row.values.map_or(FrostTileState::Clear,|v|FrostTileState::Mixed(v.to_vec()))});
    }
    Ok(ReplicaDelta{version:REPLICA_VERSION,world:binding.world,sequence:h.sequence,accepted:h.accepted,
        authoritative_area_m2:h.after.value(),frost:ThawDelta{version:h.version,radius_m:h.radius,
            face_resolution:h.resolution,newly_thawed_m2:h.area,changed_cells:h.changed_cells,changed_tiles:tiles}})
}
/// Only an actual most-recent accepted Host Arc with the private exact
/// compact paid before/after stamp may be encoded. Never create it from a
/// replay, snapshot, ACK, guest aim/direct amount or equivalent cloned delta.
pub(crate) fn encode_compact_confirmed_delta(binding:SessionBinding,host:&FrostHost,delta:&Arc<ReplicaDelta>)
    ->Result<Vec<u8>,WireError>{
    require_host_recipient(binding,host)?;
    let (before,after)=host.current_compact_delta_frontier(delta).ok_or(WireError::UnexpectedPacket)?;
    let h=DeltaHeader::from_actual(delta,before,after)?;
    h.validate(host.surface())?;
    let len=delta.frost.changed_tiles.iter().try_fold(DELTA_FIXED,|n,t|
        n.checked_add(TILE_HEADER)?.checked_add(match &t.state{FrostTileState::Clear=>0,FrostTileState::Mixed(v)=>v.len()}))
        .ok_or(WireError::Oversize)?;
    if len>MAX_FOREST_WIRE_BYTES-WRAP_BYTES{return Err(WireError::Oversize);}
    let mut payload=Vec::with_capacity(len);
    h.write(&mut payload);
    for tile in &delta.frost.changed_tiles{
        payload.push(face_byte(tile.key.face));payload.extend(tile.key.x.to_le_bytes());payload.extend(tile.key.y.to_le_bytes());
        match &tile.state{FrostTileState::Clear=>payload.push(0),FrostTileState::Mixed(v)=>{payload.push(1);payload.extend(v);}}
    }
    preflight_rows(h,&payload[DELTA_FIXED..],host.surface())?;
    wrap(binding,HOST_ROLE,DELTA,payload)
}
/// Actual next compact guest acceptance: verify complete frame/binding,
/// canonical leaf shape and exact before/after compensated bits, then the
/// genuine current prior scalar proof, BEFORE the one existing replica
/// mutation. Duplicates produce no allocated delta and no state change.
pub(crate) fn accept_compact_confirmed_delta(expected:SessionBinding,guest:&mut FrostGuest,bytes:&[u8])
    ->Result<Option<Arc<ReplicaDelta>>,WireError>{
    accept_compact_confirmed_delta_inner(expected,guest,bytes,false).map(|r|r.map(|(delta,_)|delta))
}
/// Selected paged transport's contiguous catch-up path. Same historical
/// compact delta bytes, but negotiated only by the explicit paged profile;
/// return exact current pre-merge witness for incremental Story regions.
pub(crate) fn accept_compact_confirmed_delta_with_before(expected:SessionBinding,guest:&mut FrostGuest,bytes:&[u8])
    ->Result<Option<(Arc<ReplicaDelta>,crate::thaw::BeforeTiles)>,WireError>{
    let result=accept_compact_confirmed_delta_inner(expected,guest,bytes,true)?;
    result.map(|(delta,before)|before.map(|b|(delta,b)).ok_or_else(||malformed("selected compact delta missing exact before witness"))).transpose()
}
fn accept_compact_confirmed_delta_inner(expected:SessionBinding,guest:&mut FrostGuest,bytes:&[u8],witness:bool)
    ->Result<Option<(Arc<ReplicaDelta>,Option<crate::thaw::BeforeTiles>)>,WireError>{
    if !guest.compact_world_matches(expected.world){return Err(WireError::ForeignWorld);}
    let(binding,kind,payload)=parse(bytes,HOST_ROLE)?;
    binding.ensure_expected(expected)?;
    if kind!=DELTA{return Err(WireError::UnexpectedPacket);}
    let(h,rows)=DeltaHeader::parse(payload)?;
    h.validate(guest.surface())?;
    preflight_rows(h,rows,guest.surface())?;
    let current=guest.compact_paid_area().ok_or(WireError::ForeignWorld)?;
    if h.sequence<=guest.sequence(){
        if h.sequence==guest.sequence()&&!h.after.same_bits(current){
            return Err(malformed("same compact delta sequence, different paid frontier"));
        }
        return Ok(None);
    }
    let next=guest.sequence().checked_add(1).ok_or(WireError::Replica(ReplicaError::Exhausted))?;
    if h.sequence!=next{return Err(WireError::Replica(ReplicaError::DeltaGap{expected:next,received:h.sequence}));}
    if !h.before.same_bits(current){return Err(malformed("compact delta prior paid frontier mismatch"));}
    validate_physical_delta(h,rows,guest.surface())?;
    let delta=Arc::new(materialize_delta(h,rows,binding,guest.surface())?);
    let (applied,before)=if witness{guest.apply_with_before(&delta)?}else{(guest.apply(&delta)?,None)};
    if applied!=GuestResult::Applied{return Err(malformed("compact next delta unexpectedly duplicate"));}
    if guest.sequence()!=h.sequence||guest.compact_paid_area().is_none_or(|a|!a.same_bits(h.after)){
        return Err(malformed("compact applied cumulative frontier mismatch"));
    }
    Ok(Some((delta,before)))
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::super::{
        replica::{HostResult,PeerFrontier,COMPACT_REPLICA_VERSION},
        thaw::{ClearRun,CompactFrostSnapshot,COMPACT_FROST_SNAPSHOT_VERSION,FINE_FACE_RESOLUTION},
    };
    const WORLD:WorldIdentity=WorldIdentity{epoch:3,profile:914};
    fn binding()->SessionBinding{SessionBinding::new(WORLD,2,1).unwrap()}
    fn host()->FrostHost{
        let mut h=FrostHost::new_compact(WORLD,FrostSurface::new_compact(20.,64).unwrap()).unwrap();
        h.authorize_session(1,1).unwrap();h.authorize_session(2,1).unwrap();h
    }
    fn command(h:&mut FrostHost,seq:u64,center:DVec3,budget:f64)->Arc<ReplicaDelta>{
        let result=h.apply(AuthorizedThaw{world:WORLD,id:CommandId{peer:1,session:1,sequence:seq},
            center,radius_m:1.,budget_m2:budget}).unwrap();
        let HostResult::Accepted{delta,receipt}=result else{panic!("actual accepted compact command");};
        if delta.frost.newly_thawed_m2>0.{
            let r=receipt.unwrap();let(before,after)=r.compact_frontier().unwrap();
            assert!(before.after_receipt(r.into_area_m2()).unwrap().same_bits(after));
            assert!(after.same_bits(h.compact_paid_area().unwrap()));
        }else{assert!(receipt.is_none());}
        delta
    }
    #[test]
    fn actual_compact_binding_receipt_gap_and_resync_never_replay_payment(){
        let mut h=host();let b=binding();
        let welcome=encode_compact_welcome(b,&h,COMPACT_WIRE_FROST_LIMITS).unwrap();
        assert!(is_compact_frost_frame(&welcome));
        assert!(super::super::decode_welcome(WORLD,&welcome).is_err());
        assert!(decode_compact_welcome(WORLD,2,1,&welcome,20.,64,COMPACT_WIRE_FROST_LIMITS).is_err());
        let boot=decode_compact_welcome(WORLD,2,0,&welcome,20.,64,COMPACT_WIRE_FROST_LIMITS).unwrap();
        assert_eq!(boot.binding(),b);assert_eq!(boot.sequence(),0);
        let mut g=boot.into_guest().unwrap();
        let first=command(&mut h,1,DVec3::X,0.05);
        assert!(first.frost.newly_thawed_m2>0.);
        let wire=encode_compact_confirmed_delta(b,&h,&first).unwrap();
        assert!(encode_compact_confirmed_delta(b,&h,&Arc::new((*first).clone())).is_err());
        assert!(super::super::decode_host(b,&wire).is_err());
        // Valid checksum but fabricated canonical correction: reject before
        // allocating or mutating the real next guest receipt.
        let mut forged=wire.clone();let field=HEADER_LEN+1+56;
        let fake=first.authoritative_area_m2*f64::EPSILON;
        forged[field..field+8].copy_from_slice(&fake.to_bits().to_le_bytes());
        let end=forged.len()-8;let sum=check_sum(&forged[..end]);forged[end..].copy_from_slice(&sum.to_le_bytes());
        assert!(accept_compact_confirmed_delta(b,&mut g,&forged).is_err());
        assert_eq!(g.sequence(),0);
        assert!(accept_compact_confirmed_delta(b,&mut g,&wire).unwrap().is_some());
        assert_eq!(g.compact_paid_area().unwrap().bits(),h.compact_paid_area().unwrap().bits());
        assert!(accept_compact_confirmed_delta(b,&mut g,&wire).unwrap().is_none());

        let before=g.compact_paid_area().unwrap().bits();
        let zero=command(&mut h,2,DVec3::X,0.);
        let zero_wire=encode_compact_confirmed_delta(b,&h,&zero).unwrap();
        assert!(accept_compact_confirmed_delta(b,&mut g,&zero_wire).unwrap().is_some());
        assert_eq!(g.compact_paid_area().unwrap().bits(),before);
        let missed=command(&mut h,3,DVec3::Y,0.05);
        let fourth=command(&mut h,4,DVec3::Z,0.05);
        assert!(encode_compact_confirmed_delta(b,&h,&missed).is_err());
        let gap=encode_compact_confirmed_delta(b,&h,&fourth).unwrap();
        assert!(matches!(accept_compact_confirmed_delta(b,&mut g,&gap),
            Err(WireError::Replica(ReplicaError::DeltaGap{expected:3,received:4}))));
        assert_eq!(g.sequence(),2);
        let request=encode_compact_resume_request(b,&g).unwrap();
        let request=decode_compact_resume_request(b,&request).unwrap();
        assert_eq!(request.after_sequence(),2);
        let sync=encode_compact_resync_snapshot(b,&h,&request,COMPACT_WIRE_FROST_LIMITS).unwrap();
        decode_compact_resync_snapshot(b,&sync,20.,64,COMPACT_WIRE_FROST_LIMITS).unwrap().resync_guest(&mut g).unwrap();
        assert_eq!(g.sequence(),h.sequence());
        assert_eq!(g.compact_paid_area().unwrap().bits(),h.compact_paid_area().unwrap().bits());
        h.surface().validate_compact_successor(g.surface()).unwrap();
        g.surface().validate_compact_successor(h.surface()).unwrap();
    }
    #[test]
    fn full_fine_persisted_physical_bootstrap_remains_six_runs(){
        // Detached persisted full-planet fixture only, not a live payment.
        let side=FINE_FACE_RESOLUTION/16;
        let surface=FrostSurface::from_compact_snapshot(CompactFrostSnapshot{
            version:COMPACT_FROST_SNAPSHOT_VERSION,radius_m:2000.,face_resolution:FINE_FACE_RESOLUTION,
            clear_runs:FrostFace::ALL.map(|face|ClearRun{face,start_morton:0,end_morton_exclusive:u64::from(side)*u64::from(side)}).to_vec(),
            mixed_tiles:Vec::new(),
        },COMPACT_WIRE_FROST_LIMITS).unwrap();
        let sequence=1_610_612_736u64;
        let paid=CompactPaidArea::from_parts(surface.thawed_area_m2(),0.).unwrap();
        let h=FrostHost::restore_compact(CompactReplicaMeta{version:COMPACT_REPLICA_VERSION,world:WORLD,sequence,
            area:paid,peers:vec![PeerFrontier{peer:1,session:1,sequence},PeerFrontier{peer:2,session:1,sequence:0}]},
            surface,WORLD).unwrap();
        let bytes=encode_compact_welcome(binding(),&h,COMPACT_WIRE_FROST_LIMITS).unwrap();
        assert!(bytes.len()<512);
        let g=decode_compact_welcome(WORLD,2,0,&bytes,2000.,FINE_FACE_RESOLUTION,COMPACT_WIRE_FROST_LIMITS).unwrap().into_guest().unwrap();
        assert_eq!(g.surface().compact_storage().unwrap().clear_runs,6);
        assert_eq!(g.surface().compact_storage().unwrap().clear_tiles,sequence);
        assert_eq!(g.compact_paid_area().unwrap().bits(),paid.bits());
    }
}
