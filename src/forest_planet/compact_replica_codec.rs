//! Separate fixed-field compact Host bootstrap/rejoin frame. Does not
//! replace legacy ReplicaSnapshot or the existing per-action ReplicaDelta.
//! The caller must negotiate the explicit selected compact world profile and
//! authenticate the actual peer before accepting this detached state.
use super::{CompactPaidArea,CompactReplicaMeta,FrostHost,PeerFrontier,ReplicaError,
    WorldIdentity,COMPACT_REPLICA_VERSION,MAX_PEERS};
use super::super::thaw::{FrostSurface,CompactFrostLimits,encode_compact_frost,
    decode_compact_frost,MAX_COMPACT_FROST_CODEC_BYTES};

const MAGIC:[u8;8]=*b"FRCREP01";
const HEADER_BYTES:usize=72;
const CHECKSUM_AT:usize=64;
const PEER_BYTES:usize=24;
pub const MAX_COMPACT_REPLICA_BYTES:usize=
    HEADER_BYTES+MAX_PEERS*PEER_BYTES+MAX_COMPACT_FROST_CODEC_BYTES;

fn malformed(e:impl Into<String>)->ReplicaError{ReplicaError::Malformed(e.into())}
fn word32(bytes:&[u8],at:usize)->u32{
    u32::from_le_bytes(bytes[at..at+4].try_into().expect("bounded fixed header"))
}
fn word64(bytes:&[u8],at:usize)->u64{
    u64::from_le_bytes(bytes[at..at+8].try_into().expect("bounded fixed header/peer"))
}
fn checksum(bytes:&[u8])->u64{
    bytes[..CHECKSUM_AT].iter().chain(&bytes[HEADER_BYTES..])
        .fold(0xcbf2_9ce4_8422_2325,|h,&b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}
fn peer_at(bytes:&[u8],i:usize)->PeerFrontier{
    let at=HEADER_BYTES+i*PEER_BYTES;
    PeerFrontier{peer:word64(bytes,at),session:word64(bytes,at+8),sequence:word64(bytes,at+16)}
}

/// Same actual Host sequence, exact paid correction/peer frontier and
/// sole real compact mask. Existing codec bounds apply before allocation;
/// no frost leaf expansion or duplicate authoritative mutable state.
pub fn encode_compact_replica(
    host:&FrostHost,limits:CompactFrostLimits,max_bytes:usize,
)->Result<Vec<u8>,ReplicaError>{
    let meta=host.compact_metadata()?;
    meta.validate(host.surface(),meta.world)?;
    let limit=max_bytes.min(MAX_COMPACT_REPLICA_BYTES);
    let overhead=HEADER_BYTES+meta.peers.len()*PEER_BYTES;
    let frost_limit=limit.checked_sub(overhead).ok_or_else(||malformed("compact replica frame bound"))?;
    let frost=encode_compact_frost(host.surface(),limits,frost_limit).map_err(malformed)?;
    let total=overhead.checked_add(frost.len()).filter(|&n|n<=limit)
        .ok_or_else(||malformed("compact replica frame bound"))?;
    let mut bytes=Vec::with_capacity(total);
    bytes.extend(MAGIC);
    bytes.extend(COMPACT_REPLICA_VERSION.to_le_bytes());
    bytes.extend(0u16.to_le_bytes());
    bytes.extend(meta.world.epoch.to_le_bytes());bytes.extend(meta.world.profile.to_le_bytes());
    bytes.extend(meta.sequence.to_le_bytes());
    bytes.extend(meta.area.value().to_bits().to_le_bytes());
    bytes.extend(meta.area.correction().to_bits().to_le_bytes());
    bytes.extend((meta.peers.len()as u32).to_le_bytes());
    bytes.extend((frost.len()as u64).to_le_bytes());
    bytes.extend(0u64.to_le_bytes());
    for peer in meta.peers{
        bytes.extend(peer.peer.to_le_bytes());bytes.extend(peer.session.to_le_bytes());
        bytes.extend(peer.sequence.to_le_bytes());
    }
    bytes.extend(frost);
    if bytes.len()!=total{return Err(malformed("compact replica exact frame length changed"));}
    let sum=checksum(&bytes);bytes[CHECKSUM_AT..HEADER_BYTES].copy_from_slice(&sum.to_le_bytes());
    Ok(bytes)
}

/// Decode one detached typed compact bootstrap. Exact frame/count/checksum
/// and peer frontier checks precede any variable row allocation. The fixed
/// embedded compact codec separately validates expected physical shape,
/// canonical rows and bounds before constructing the one FrostSurface.
pub fn decode_compact_replica(
    bytes:&[u8],expected_world:WorldIdentity,expected_radius_m:f64,
    expected_face_resolution:u32,limits:CompactFrostLimits,max_bytes:usize,
)->Result<(CompactReplicaMeta,FrostSurface),ReplicaError>{
    let limit=max_bytes.min(MAX_COMPACT_REPLICA_BYTES);
    if bytes.len()<HEADER_BYTES||bytes.len()>limit{
        return Err(malformed("truncated/oversized compact replica frame"));
    }
    if bytes[..8]!=MAGIC
        ||u16::from_le_bytes(bytes[8..10].try_into().unwrap())!=COMPACT_REPLICA_VERSION
        ||bytes[10..12]!=[0;2]{
        return Err(ReplicaError::ForeignWorld);
    }
    let world=WorldIdentity{epoch:word64(bytes,12),profile:word64(bytes,20)};
    if world!=expected_world||!world.valid(){return Err(ReplicaError::ForeignWorld);}
    let sequence=word64(bytes,28);
    let area=CompactPaidArea::from_parts(f64::from_bits(word64(bytes,36)),
        f64::from_bits(word64(bytes,44))).map_err(malformed)?;
    // Reject noncanonical signed-zero correction rather than silently
    // normalizing wire/persisted bits of the same selected frontier.
    if area.correction().to_bits()!=word64(bytes,44){return Err(malformed("noncanonical compact area correction"));}
    let peers=word32(bytes,52)as usize;
    if peers>MAX_PEERS{return Err(ReplicaError::PeerCapacity);}
    let frost_len=usize::try_from(word64(bytes,56)).map_err(|_|malformed("compact frost size overflow"))?;
    let overhead=HEADER_BYTES+peers*PEER_BYTES;
    let total=overhead.checked_add(frost_len).ok_or_else(||malformed("compact replica size overflow"))?;
    if frost_len>MAX_COMPACT_FROST_CODEC_BYTES||total!=bytes.len()
        ||word64(bytes,CHECKSUM_AT)!=checksum(bytes){
        return Err(malformed("compact replica exact size/checksum mismatch"));
    }
    let(mut prev,mut sum)=(0u64,0u64);
    for i in 0..peers{
        let p=peer_at(bytes,i);
        if p.peer<=prev||p.session==0||p.sequence>sequence{
            return Err(malformed("invalid compact peer frontier"));
        }
        prev=p.peer;sum=sum.checked_add(p.sequence).ok_or(ReplicaError::Exhausted)?;
    }
    if sum>sequence{return Err(malformed("compact peer frontiers exceed global sequence"));}
    let surface=decode_compact_frost(&bytes[overhead..],expected_radius_m,expected_face_resolution,
        limits,limit-overhead).map_err(malformed)?;
    let meta=CompactReplicaMeta{version:COMPACT_REPLICA_VERSION,world,sequence,area,
        peers:(0..peers).map(|i|peer_at(bytes,i)).collect()};
    meta.validate(&surface,expected_world)?;
    Ok((meta,surface))
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::{AuthorizedThaw,CommandId,FrostGuest,HostResult,GuestResult};
    use bevy::math::DVec3;
    const WORLD:WorldIdentity=WorldIdentity{epoch:12,profile:77};
    fn limits()->CompactFrostLimits{CompactFrostLimits{clear_runs:64,mixed_tiles:64,mixed_bytes:64*256}}
    fn encode(host:&FrostHost)->Vec<u8>{encode_compact_replica(host,limits(),MAX_COMPACT_REPLICA_BYTES).unwrap()}
    fn decode(b:&[u8])->Result<(CompactReplicaMeta,FrostSurface),ReplicaError>{
        decode_compact_replica(b,WORLD,20.,32,limits(),MAX_COMPACT_REPLICA_BYTES)
    }
    fn recalc(bytes:&mut[u8]){let sum=checksum(bytes);bytes[CHECKSUM_AT..HEADER_BYTES].copy_from_slice(&sum.to_le_bytes());}
    fn command(sequence:u64)->AuthorizedThaw{AuthorizedThaw{world:WORLD,id:CommandId{peer:1,session:1,sequence},
        center:DVec3::X,radius_m:1.55,budget_m2:0.03}}
    #[test]
    fn exact_compact_actual_leaf_receipt_and_rejoin(){
        let mut host=FrostHost::new_compact(WORLD,FrostSurface::new_compact(20.,32).unwrap()).unwrap();
        host.authorize_session(1,1).unwrap();
        let initial=encode(&host);
        let(meta,surface)=decode(&initial).unwrap();
        let mut guest=FrostGuest::join_compact(meta,surface,WORLD).unwrap();
        let mut positive=0;
        for seq in 1..=4{
            let before=host.compact_paid_area().unwrap();
            let HostResult::Accepted{delta,receipt}=host.apply(command(seq)).unwrap()else{panic!("new command");};
            if let Some(r)=receipt{
                positive+=1;
                let(a,b)=r.compact_frontier().unwrap();
                assert!(a.same_bits(before));
                assert!(b.same_bits(host.compact_paid_area().unwrap()));
                assert!(a.after_receipt(r.into_area_m2()).unwrap().same_bits(b));
            }else{
                assert!(before.same_bits(host.compact_paid_area().unwrap()));
            }
            assert_eq!(guest.apply(&delta),Ok(GuestResult::Applied));
            assert_eq!(guest.apply(&delta),Ok(GuestResult::Duplicate));
            assert!(guest.compact_paid_area().unwrap().same_bits(host.compact_paid_area().unwrap()));
        }
        assert!(positive>0);
        let before=host.compact_paid_area().unwrap();
        assert!(matches!(host.apply(command(4)).unwrap(),HostResult::Duplicate{..}));
        assert!(before.same_bits(host.compact_paid_area().unwrap()));
        let mut zero=command(5);zero.budget_m2=0.;
        let HostResult::Accepted{delta,receipt:None}=host.apply(zero).unwrap()else{panic!("zero command");};
        guest.apply(&delta).unwrap();
        assert!(before.same_bits(host.compact_paid_area().unwrap()));
        let bytes=encode(&host);
        let(meta,surface)=decode(&bytes).unwrap();
        let restored=FrostHost::restore_compact(meta,surface,WORLD).unwrap();
        assert_eq!(encode(&restored),bytes);
        let(meta,surface)=decode(&bytes).unwrap();
        guest.resync_compact(meta,surface).unwrap();
        assert_eq!(guest.sequence(),host.sequence());
        assert!(host.try_legacy_snapshot().is_err());
        let(meta,surface)=decode(&initial).unwrap();
        assert!(guest.resync_compact(meta,surface).is_err());
    }
    #[test]
    fn raw_bounds_wrong_world_and_noncanonical_frontier(){
        let mut host=FrostHost::new_compact(WORLD,FrostSurface::new_compact(20.,32).unwrap()).unwrap();
        host.authorize_session(1,1).unwrap();
        let b=encode(&host);
        let mut wrong=b.clone();wrong[52..56].copy_from_slice(&u32::MAX.to_le_bytes());recalc(&mut wrong);
        assert!(decode(&wrong).is_err());
        let mut wrong=b.clone();wrong[20..28].copy_from_slice(&78u64.to_le_bytes());recalc(&mut wrong);
        assert!(decode(&wrong).is_err());
        let mut wrong=b.clone();wrong[36..44].copy_from_slice(&1f64.to_bits().to_le_bytes());recalc(&mut wrong);
        assert!(decode(&wrong).is_err());
        let mut wrong=b.clone();wrong[44..52].copy_from_slice(&(-0f64).to_bits().to_le_bytes());recalc(&mut wrong);
        assert!(decode(&wrong).is_err());
        let mut wrong=b.clone();wrong[HEADER_BYTES+16..HEADER_BYTES+24].copy_from_slice(&1u64.to_le_bytes());recalc(&mut wrong);
        assert!(decode(&wrong).is_err());
        let mut wrong=b.clone();wrong[56..64].copy_from_slice(&u64::MAX.to_le_bytes());recalc(&mut wrong);
        assert!(decode(&wrong).is_err());
        assert!(decode_compact_replica(&b,WORLD,20.,32,limits(),b.len()-1).is_err());
        assert!(encode_compact_replica(&host,limits(),b.len()-1).is_err());
        assert!(FrostHost::new(WORLD,FrostSurface::new_compact(20.,32).unwrap()).is_err());
        let mut progressed=FrostSurface::new_compact(20.,32).unwrap();
        progressed.apply_disc(DVec3::X,2.,255).unwrap();
        let(meta,_)=decode(&b).unwrap();
        let mut wrong=meta;wrong.area=CompactPaidArea::from_parts(progressed.thawed_area_m2(),0.).unwrap();
        assert!(FrostHost::restore_compact(wrong,progressed,WORLD).is_err());
    }
}
