//! Separate explicit compact whole-globe checkpoint core. The first
//! standalone route is actual tool-only Normal authority; external spending
//! remains reserved for the existing typed extended ledger integration.
//! No fake empty legacy FrostSave, migration, second live authority or debit.
use super::*;
use crate::{
    global_save_adapter::{PreparedGlobalRestore,capture_wallet_metadata,prepare_compact_global_wallet},
    replica::{CompactPaidArea,CompactReplicaMeta,COMPACT_REPLICA_VERSION},
    save::{ForestWorldIdentity,ForestWallet},
    thaw::{CompactFrostLimits,FINE_FACE_RESOLUTION,MAX_COMPACT_FROST_CODEC_BYTES,
        encode_compact_frost,decode_compact_frost},
};

const MAGIC:[u8;8]=*b"FRGLBCM1";
const SCHEMA:u16=1;
const HEADER:usize=84;
const CHECKSUM_AT:usize=76;
const MAX_WALLET_META_BYTES:usize=64*1024;
const NET_HEADER:usize=24;
const PEER_BYTES:usize=24;
const MAX_NET_BYTES:usize=NET_HEADER+MAX_PEERS*PEER_BYTES;
pub const MAX_COMPACT_CHECKPOINT_BYTES:usize=HEADER+MAX_WALLET_META_BYTES+MAX_STORY_BYTES
    +MAX_NET_BYTES+MAX_OBJECT_BYTES+MAX_COMPACT_FROST_CODEC_BYTES;

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
struct WalletMetadata{world:ForestWorldIdentity,wallet:ForestWallet}
/// Borrowed current exact capture. It cannot coexist with mutation of the
/// very same FrostSurface and never clones its full state.
pub struct CompactCheckpointRead<'a>{
    metadata:WalletMetadata,area:CompactPaidArea,story:StorySnapshot,
    network:Option<NetworkFrontier>,objects:Option<ObjectMarkSnapshot>,
    profile:u64,source:u64,configured:bool,frost:&'a FrostSurface,
}
/// Decoded and physically validated detached state. One actual compact
/// surface is owned by the prepared restore; no separate replica mask.
pub struct CompactGlobalCheckpoint{
    prepared:PreparedGlobalRestore,metadata:WalletMetadata,area:CompactPaidArea,
    story:GlobalStoryAdapter,network:Option<NetworkFrontier>,objects:GlobalObjectMarks,
    profile:u64,source:u64,configured:bool,
}

/// Compact restore result is deliberately not the legacy LoadedAuthority:
/// old resume paths expect a leaf ReplicaSnapshot, which cannot represent
/// a progressed compact mask. The future selected adapter must handle this
/// explicit authority shape and use the exact compact frontier.
pub enum LoadedCompactAuthority{
    Solo(FrostSurface),
    Host(FrostHost),
}
impl LoadedCompactAuthority{
    pub fn surface(&self)->&FrostSurface{
        match self{Self::Solo(f)=>f,Self::Host(h)=>h.surface()}
    }
    pub fn compact_replica_metadata(&self)->Result<Option<CompactReplicaMeta>,String>{
        match self{
            Self::Solo(_)=>Ok(None),
            Self::Host(h)=>h.compact_metadata().map(Some).map_err(|e|format!("compact Host metadata: {e:?}")),
        }
    }
}
pub struct LoadedCompactGlobalCheckpoint{
    pub authority:LoadedCompactAuthority,
    pub economy:ForestEconomy,
    pub story:GlobalStoryAdapter,
    pub source_sequence:u64,
    pub authority_profile:u64,
    pub object_marks:GlobalObjectMarks,
}

/// New explicit storage profile domain over the actual independently
/// computed immutable authority profile. Never reuse an old profile or
/// infer this selection just because a file happens to contain new rows.
pub fn compact_checkpoint_profile(base:u64)->Result<u64,String>{
    if base==0{return Err("missing actual base authority profile".into());}
    let mut bytes=b"ForestSurfaceV1/compact-checkpoint-profile-v1\0".to_vec();
    bytes.extend(base.to_le_bytes());bytes.extend(SCHEMA.to_le_bytes());
    bytes.extend(COMPACT_REPLICA_VERSION.to_le_bytes());
    bytes.extend(crate::thaw::COMPACT_FROST_SNAPSHOT_VERSION.to_le_bytes());
    let p=checksum(&bytes);
    if p==0||p==base{return Err("invalid compact authority profile token".into());}
    Ok(p)
}
fn context_terrain(context:&CheckpointContext<'_>)->Result<ForestTerrain,String>{
    // Like existing actual core Common Story adapter: the frozen generated
    // terrain/layout recipe must be the same one as this checkpoint.
    if context.sandbox||context.story_settings.planet_completion_reward!=0
        ||context.story_settings.village_milestones.iter().any(|m|m.reward!=0){
        return Err("compact tool-only checkpoint requires Normal authority and existing no-reward story profile".into());
    }
    let id=context.profile.identity();
    let terrain=ForestTerrain::with_settings(id.seed,id.radius_m,id.terrain.into())
        .map_err(|e|format!("compact frozen terrain: {e}"))?;
    if global_save_adapter::global_save_profile(&terrain,context.layout,id.nominal_frost_thickness_m)?
        !=*context.profile{return Err("foreign compact actual frozen layout".into());}
    Ok(terrain)
}
fn validate_physical(
    context:&CheckpointContext<'_>,metadata:&WalletMetadata,area:CompactPaidArea,
    frost:&FrostSurface,story:&StorySnapshot,configured:bool,source:u64,
)->Result<(),String>{
    metadata.world.validate()?;
    if &metadata.world!=context.profile.identity()||!frost.is_compact()
        ||frost.radius_m().to_bits()!=metadata.world.radius_m.to_bits()
        ||frost.face_resolution()!=FINE_FACE_RESOLUTION||metadata.wallet.sandbox
        ||metadata.wallet.paid_area_m2.to_bits()!=area.value().to_bits(){
        return Err("foreign compact actual wallet/world/raster".into());
    }
    if source==0&&(frost.stored_tiles()!=0||area.value()!=0.||area.correction()!=0.){
        return Err("compact progress without actual source frontier".into());
    }
    let physical=frost.thawed_area_m2();
    let catalog=ForestWalletCatalog::validate_wallet(&metadata.wallet,configured)?;
    metadata.wallet.validate_catalog(physical,0.,catalog)?;
    if !area.matches_physical(physical){return Err("compact wallet differs from actual physical area".into());}
    // Exact read-only projection of actual physical buckets; never synthesize
    // a paid receipt just to inspect checkpoint state.
    let partition=RegionPartition::from_layout(context.layout,frost,context.story_settings.village_region_extra_m)
        .map_err(|e|e.to_string())?;
    if story.progression.config.world!=partition.world(){return Err("foreign compact physical story partition".into());}
    let projection=partition.project_compact_regions(frost).map_err(|e|e.to_string())?;
    story.regions.validate_compact_projection(&projection).map_err(|e|e.to_string())?;
    Ok(())
}
fn tool_only(economy:&ForestEconomy,wallet:&ForestWallet,owned:&[usize],selected:usize)->Result<(),String>{
    let subtotal=economy.persisted_tool_subtotal(owned,selected)?;
    let tolerance=64.*f64::EPSILON*wallet.spent.abs().max(subtotal.abs()).max(1.);
    if !wallet.spent.is_finite()||(wallet.spent-subtotal).abs()>tolerance{
        return Err("compact core cannot publish/restore external spending without actual typed ledger".into());
    }
    Ok(())
}
fn validate_network(network:Option<&NetworkFrontier>,profile:u64,source:u64,
    area:CompactPaidArea,frost:&FrostSurface,expectation:CheckpointExpectation)->Result<(),String>{
    if source<expectation.minimum_source_sequence{return Err("compact checkpoint older than trusted source frontier".into());}
    match (expectation.authority,network){
        (AuthorityExpectation::Solo,None)=>Ok(()),
        (AuthorityExpectation::Host(expected),Some(n)) if expected.is_none_or(|w|w==n.world)=>{
            if n.version!=COMPACT_REPLICA_VERSION||n.world.profile!=profile
                ||n.sequence!=source||n.peers.len()>MAX_PEERS{
                return Err("foreign compact exact network metadata".into());
            }
            CompactReplicaMeta{version:n.version,world:n.world,sequence:n.sequence,area,peers:n.peers.clone()}
                .validate(frost,n.world).map_err(|e|format!("compact replica metadata: {e:?}"))
        }
        _=>Err("compact checkpoint role/expected world mismatch".into()),
    }
}

/// Actual tool-only capture. A Host must supply its very same canonical
/// FrostSurface pointer and real frontier, not a reconstruction or guest read.
pub fn capture_compact_tool_only<'a>(
    context:&CheckpointContext<'_>,frost:&'a FrostSurface,economy:&ForestEconomy,
    story:&GlobalStoryAdapter,host:Option<&FrostHost>,objects:Option<ObjectMarkSnapshot>,
    configured:bool,
)->Result<CompactCheckpointRead<'a>,String>{
    let terrain=context_terrain(context)?;
    let area=CompactPaidArea::from_bits(economy.compact_paid_area_bits()
        .ok_or("actual compact economy not selected")?)?;
    let(wallet,_)=capture_wallet_metadata(economy,configured)?;
    let owned:Vec<_>=(0..economy.tools().len()).filter(|&i|economy.is_owned(i)).collect();
    tool_only(economy,&wallet,&owned,economy.selected_index())?;
    let profile=compact_checkpoint_profile(global_checkpoint_network_profile(context.profile,economy,context.story_settings)?)?;
    let source=story.last_source_sequence();
    let snapshot=story.checkpoint(frost,economy.area()).map_err(|e|e.to_string())?;
    let metadata=WalletMetadata{world:context.profile.identity().clone(),wallet};
    validate_physical(context,&metadata,area,frost,&snapshot,configured,source)?;
    let network=if let Some(h)=host{
        if !std::ptr::eq(h.surface(),frost)||h.sequence()!=source{
            return Err("compact checkpoint is not actual same Host surface/source".into());
        }
        let m=h.compact_metadata().map_err(|e|format!("compact Host metadata: {e:?}"))?;
        if m.world.profile!=profile||!m.area.same_bits(area){
            return Err("compact Host paid frontier/profile differs from same wallet".into());
        }
        Some(NetworkFrontier{version:m.version,world:m.world,sequence:m.sequence,peers:m.peers})
    }else{None};
    let expectation=network.as_ref().map_or_else(CheckpointExpectation::solo,
        |n|CheckpointExpectation::host(Some(n.world),source));
    validate_network(network.as_ref(),profile,source,area,frost,expectation)?;
    let _=restore_objects(context.layout,&terrain,objects.as_ref())?;
    Ok(CompactCheckpointRead{metadata,area,story:snapshot,network,objects,profile,source,configured,frost})
}

fn at64(bytes:&[u8],at:usize)->u64{u64::from_le_bytes(bytes[at..at+8].try_into().expect("bounded compact checkpoint header"))}
fn at32(bytes:&[u8],at:usize)->u32{u32::from_le_bytes(bytes[at..at+4].try_into().expect("bounded compact network header"))}
fn frame_sum(bytes:&[u8])->u64{
    bytes[..CHECKSUM_AT].iter().chain(&bytes[HEADER..]).fold(0xcbf2_9ce4_8422_2325,|h,&b|
        (h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}
fn encode_net(network:Option<&NetworkFrontier>)->Result<Vec<u8>,String>{
    let Some(n)=network else{return Ok(Vec::new());};
    if n.peers.len()>MAX_PEERS||n.version!=COMPACT_REPLICA_VERSION{
        return Err("compact network metadata bounds".into());
    }
    let mut out=Vec::with_capacity(NET_HEADER+n.peers.len()*PEER_BYTES);
    out.extend(n.version.to_le_bytes());out.extend(0u16.to_le_bytes());
    out.extend(n.world.epoch.to_le_bytes());out.extend(n.world.profile.to_le_bytes());
    out.extend((n.peers.len()as u32).to_le_bytes());
    for p in &n.peers{out.extend(p.peer.to_le_bytes());out.extend(p.session.to_le_bytes());out.extend(p.sequence.to_le_bytes());}
    Ok(out)
}
fn decode_net(bytes:&[u8],source:u64,profile:u64,expect:CheckpointExpectation)->Result<Option<NetworkFrontier>,String>{
    if bytes.is_empty(){
        return if matches!(expect.authority,AuthorityExpectation::Solo){Ok(None)}else{Err("missing compact Host frontier".into())};
    }
    if bytes.len()<NET_HEADER||bytes.len()>MAX_NET_BYTES||u16::from_le_bytes(bytes[0..2].try_into().unwrap())!=COMPACT_REPLICA_VERSION
        ||bytes[2..4]!=[0;2]{
        return Err("invalid compact network fixed header".into());
    }
    let world=WorldIdentity{epoch:at64(bytes,4),profile:at64(bytes,12)};
    if world.epoch==0||world.profile!=profile||!matches!(expect.authority,AuthorityExpectation::Host(w)if w.is_none_or(|v|v==world)){
        return Err("foreign compact actual Host profile/epoch".into());
    }
    let count=at32(bytes,20)as usize;
    if count>MAX_PEERS||bytes.len()!=NET_HEADER+count*PEER_BYTES{
        return Err("compact network exact count/length".into());
    }
    let(mut prev,mut sum)=(0u64,0u64);
    for row in bytes[NET_HEADER..].chunks_exact(PEER_BYTES){
        let(peer,session,seq)=(at64(row,0),at64(row,8),at64(row,16));
        if peer<=prev||session==0||seq>source{return Err("invalid compact saved peer frontier".into());}
        prev=peer;sum=sum.checked_add(seq).ok_or("compact network source overflow")?;
    }
    if sum>source{return Err("compact peer frontiers exceed actual source".into());}
    let peers=bytes[NET_HEADER..].chunks_exact(PEER_BYTES).map(|row|
        PeerFrontier{peer:at64(row,0),session:at64(row,8),sequence:at64(row,16)}).collect();
    Ok(Some(NetworkFrontier{version:COMPACT_REPLICA_VERSION,world,sequence:source,peers}))
}

/// Encode only the previously typed actual borrowed capture, not arbitrary
/// serialized caller-supplied wallet/area/peer metadata. Fixed outer lengths
/// and existing fixed frost/object payloads are explicit and bounded.
pub fn encode_compact_checkpoint(
    read:&CompactCheckpointRead<'_>,limits:CompactFrostLimits,max_bytes:usize,
)->Result<Vec<u8>,String>{
    let wallet=postcard::to_stdvec(&read.metadata).map_err(|e|e.to_string())?;
    let story=postcard::to_stdvec(&read.story).map_err(|e|e.to_string())?;
    let network=encode_net(read.network.as_ref())?;
    let objects=read.objects.as_ref().map(pack_objects).transpose()?.unwrap_or_default();
    if wallet.is_empty()||wallet.len()>MAX_WALLET_META_BYTES||story.is_empty()||story.len()>MAX_STORY_BYTES
        ||network.len()>MAX_NET_BYTES||objects.len()>MAX_OBJECT_BYTES{
        return Err("compact checkpoint metadata bounds".into());
    }
    let limit=max_bytes.min(MAX_COMPACT_CHECKPOINT_BYTES);
    let overhead=HEADER+wallet.len()+story.len()+network.len()+objects.len();
    let remaining=limit.checked_sub(overhead).ok_or("compact checkpoint frame bound")?;
    let frost=encode_compact_frost(read.frost,limits,remaining)?;
    let total=overhead.checked_add(frost.len()).filter(|&n|n<=limit).ok_or("compact checkpoint frame bound")?;
    let mut out=Vec::with_capacity(total);
    out.extend(MAGIC);out.extend(SCHEMA.to_le_bytes());out.extend((read.configured as u16).to_le_bytes());
    for v in [read.profile,read.source,read.area.correction().to_bits(),wallet.len()as u64,story.len()as u64,
        network.len()as u64,objects.len()as u64,frost.len()as u64,0]{
        out.extend(v.to_le_bytes());
    }
    out.extend(wallet);out.extend(story);out.extend(network);out.extend(objects);out.extend(frost);
    if out.len()!=total{return Err("compact checkpoint frame length changed".into());}
    let sum=frame_sum(&out);out[CHECKSUM_AT..HEADER].copy_from_slice(&sum.to_le_bytes());
    Ok(out)
}
fn postcard_exact<T:serde::de::DeserializeOwned>(bytes:&[u8],what:&str)->Result<T,String>{
    let(v,rest)=postcard::take_from_bytes(bytes).map_err(|e|format!("compact {what}: {e}"))?;
    if !rest.is_empty(){return Err(format!("trailing compact {what} bytes"));}
    Ok(v)
}

/// Read actual independently supplied context/configuration first, then
/// exact fixed sections. No global legacy leaf snapshot, raw external
/// spending restore or live state replacement on failure.
pub fn decode_compact_checkpoint(
    bytes:&[u8],context:&CheckpointContext<'_>,configured:bool,
    expectation:CheckpointExpectation,limits:CompactFrostLimits,max_bytes:usize,
)->Result<CompactGlobalCheckpoint,String>{
    let limit=max_bytes.min(MAX_COMPACT_CHECKPOINT_BYTES);
    if bytes.len()<HEADER||bytes.len()>limit||bytes[..8]!=MAGIC
        ||u16::from_le_bytes(bytes[8..10].try_into().unwrap())!=SCHEMA
        ||u16::from_le_bytes(bytes[10..12].try_into().unwrap())!=configured as u16{
        return Err("foreign/truncated compact checkpoint frame/capability".into());
    }
    let(profile,source)=(at64(bytes,12),at64(bytes,20));
    if source<expectation.minimum_source_sequence{return Err("compact checkpoint older than trusted source".into());}
    let section_limits=[MAX_WALLET_META_BYTES,MAX_STORY_BYTES,MAX_NET_BYTES,MAX_OBJECT_BYTES,MAX_COMPACT_FROST_CODEC_BYTES];
    let mut ends=[HEADER;6];
    for i in 0..5{
        let n=usize::try_from(at64(bytes,36+8*i)).map_err(|_|"compact checkpoint length overflow")?;
        if n>section_limits[i]||((i==0||i==1||i==4)&&n==0){return Err("compact checkpoint section length bounds".into());}
        ends[i+1]=ends[i].checked_add(n).ok_or("compact checkpoint length overflow")?;
    }
    if ends[5]!=bytes.len()||at64(bytes,CHECKSUM_AT)!=frame_sum(bytes){
        return Err("compact checkpoint exact section length/checksum mismatch".into());
    }
    let terrain=context_terrain(context)?;
    let economy=if configured{ForestEconomy::load_for_extended(context.asset_root,true)?}
        else{ForestEconomy::load(context.asset_root,false)?};
    let actual=compact_checkpoint_profile(global_checkpoint_network_profile(context.profile,&economy,context.story_settings)?)?;
    if profile!=actual{return Err("foreign actual compact authority profile".into());}
    let metadata:WalletMetadata=postcard_exact(&bytes[ends[0]..ends[1]],"wallet metadata")?;
    metadata.world.validate()?;
    if &metadata.world!=context.profile.identity()||metadata.wallet.sandbox{
        return Err("foreign compact wallet world/role".into());
    }
    let _=ForestWalletCatalog::validate_wallet(&metadata.wallet,configured)?;
    let area=CompactPaidArea::from_bits((metadata.wallet.paid_area_m2.to_bits(),at64(bytes,28)))?;
    let network=decode_net(&bytes[ends[2]..ends[3]],source,profile,expectation)?;
    let snapshot:StorySnapshot=postcard_exact(&bytes[ends[1]..ends[2]],"story")?;
    let object_snapshot=if ends[3]==ends[4]{None}else{Some(unpack_objects(&bytes[ends[3]..ends[4]])?)};
    let frost=decode_compact_frost(&bytes[ends[4]..ends[5]],metadata.world.radius_m,FINE_FACE_RESOLUTION,
        limits,limit-ends[4])?;
    validate_physical(context,&metadata,area,&frost,&snapshot,configured,source)?;
    validate_network(network.as_ref(),profile,source,area,&frost,expectation)?;
    let story=GlobalStoryAdapter::restore_host(context.layout,&frost,context.story_settings,
        snapshot,metadata.wallet.paid_area_m2).map_err(|e|e.to_string())?;
    if story.last_source_sequence()!=source{return Err("compact story source frontier mismatch".into());}
    let objects=restore_objects(context.layout,&terrain,object_snapshot.as_ref())?;
    let prepared=prepare_compact_global_wallet(context.profile,frost,&metadata.wallet,economy,configured)?;
    tool_only(&prepared.economy,&metadata.wallet,&prepared.owned,prepared.selected)?;
    Ok(CompactGlobalCheckpoint{prepared,metadata,area,story,network,objects,profile,source,configured})
}

/// Publishable detached tool-only result. The actual configured catalog,
/// tool spend and same exact compensated paid area are restored directly;
/// external spend is specifically not accepted by this entry point.
pub fn restore_compact_tool_only(checkpoint:CompactGlobalCheckpoint)->Result<LoadedCompactGlobalCheckpoint,String>{
    let CompactGlobalCheckpoint{prepared,metadata,area,story,network,objects,profile,source,configured}=checkpoint;
    tool_only(&prepared.economy,&metadata.wallet,&prepared.owned,prepared.selected)?;
    let economy=prepared.economy.detached_compact_tool_restore(area.bits(),metadata.wallet.spent,
        &prepared.owned,prepared.selected)?;
    let(actual,_)=capture_wallet_metadata(&economy,configured)?;
    if actual!=metadata.wallet||economy.compact_paid_area_bits()!=Some(area.bits()){
        return Err("compact actual tool-only wallet recapture differs".into());
    }
    let authority=if let Some(n)=network{
        let meta=CompactReplicaMeta{version:n.version,world:n.world,sequence:n.sequence,area,peers:n.peers};
        let host=FrostHost::restore_compact(meta,prepared.frost,n.world).map_err(|e|format!("compact host restore: {e:?}"))?;
        if host.compact_paid_area().is_none_or(|a|a.bits()!=area.bits()){
            return Err("restored compact host/wallet frontier differs".into());
        }
        LoadedCompactAuthority::Host(host)
    }else{LoadedCompactAuthority::Solo(prepared.frost)};
    Ok(LoadedCompactGlobalCheckpoint{authority,economy,story,source_sequence:source,authority_profile:profile,object_marks:objects})
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{layout::ForestLayoutSettings,progression::{VillageMilestone,VillageStatus},
        replica::{AuthorizedThaw,CommandId,HostResult}};
    use std::{path::PathBuf,sync::OnceLock};
    const R:f64=2000.;
    fn world()->&'static(ForestLayout,GlobalSaveProfile,StorySettings){
        static FIXTURE:OnceLock<(ForestLayout,GlobalSaveProfile,StorySettings)>=OnceLock::new();
        FIXTURE.get_or_init(||{
            let terrain=ForestTerrain::new(42,R).unwrap();
            let layout=ForestLayout::new(&terrain,ForestLayoutSettings::default()).unwrap();
            let profile=global_save_adapter::global_save_profile(&terrain,&layout,0.15).unwrap();
            let settings=StorySettings{village_region_extra_m:0.,
                village_milestones:vec![
                    VillageMilestone{id:1,threshold_ppm:200_000,status:VillageStatus::LightsOn,reward:0},
                    VillageMilestone{id:2,threshold_ppm:600_000,status:VillageStatus::Habitable,reward:0},
                    VillageMilestone{id:3,threshold_ppm:1_000_000,status:VillageStatus::Restored,reward:0},
                ],planet_completion_reward:0};
            (layout,profile,settings)
        })
    }
    fn limits()->CompactFrostLimits{CompactFrostLimits{clear_runs:256,mixed_tiles:256,mixed_bytes:256*256}}
    fn recalc(bytes:&mut[u8]){let sum=frame_sum(bytes);bytes[CHECKSUM_AT..HEADER].copy_from_slice(&sum.to_le_bytes());}

    #[test]
    fn actual_compact_tool_only_host_checkpoint_and_wrong_header(){
        let root=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let (layout,profile,settings)=world();
        let context=CheckpointContext{profile,layout,story_settings:settings,asset_root:&root,sandbox:false};
        let mut economy=ForestEconomy::load(&root,false).unwrap();
        economy.enable_compact_paid_area().unwrap();
        let actual_profile=compact_checkpoint_profile(global_checkpoint_network_profile(profile,&economy,settings).unwrap()).unwrap();
        let world=WorldIdentity{epoch:42,profile:actual_profile};
        // Even manual misuse of the historically public Host enum cannot
        // expand a compact mask through the old optional Snapshot getter.
        let legacy_facade=LoadedAuthority::Host(FrostHost::new_compact(world,
            FrostSurface::new_compact(R,FINE_FACE_RESOLUTION).unwrap()).unwrap());
        assert!(legacy_facade.replica_snapshot().is_none());
        let mut host=FrostHost::new_compact(world,FrostSurface::new_compact(R,FINE_FACE_RESOLUTION).unwrap()).unwrap();
        host.authorize_session(1,1).unwrap();
        let mut story=GlobalStoryAdapter::new(layout,host.surface(),settings).unwrap();
        let center=layout.villages().iter().find(|v|v.is_homebase).unwrap().direction;
        let(pulse,_)=economy.server_pulse_profile(0).unwrap();
        let (result,before)=host.apply_with_before(AuthorizedThaw{
            world,id:CommandId{peer:1,session:1,sequence:1},center,
            radius_m:f64::from(pulse.radius_m),budget_m2:pulse.budget_m2,
        }).unwrap();
        let HostResult::Accepted{delta,receipt:Some(receipt)}=result else{panic!("actual positive fine receipt");};
        let(a,b)=receipt.compact_frontier().unwrap();
        economy.record_compact_confirmed_receipt(receipt.into_area_m2(),a.bits(),b.bits()).unwrap();
        story.accept_host_delta_with_frontier(delta.sequence,host.surface(),&delta.frost,&before.unwrap(),economy.area()).unwrap();
        let read=capture_compact_tool_only(&context,host.surface(),&economy,&story,Some(&host),None,false).unwrap();
        let bytes=encode_compact_checkpoint(&read,limits(),MAX_COMPACT_CHECKPOINT_BYTES).unwrap();
        let expect=CheckpointExpectation::host(Some(world),host.sequence());
        let decoded=decode_compact_checkpoint(&bytes,&context,false,expect,limits(),MAX_COMPACT_CHECKPOINT_BYTES).unwrap();
        let loaded=restore_compact_tool_only(decoded).unwrap();
        assert_eq!(loaded.source_sequence,host.sequence());
        assert_eq!(loaded.economy.compact_paid_area_bits(),economy.compact_paid_area_bits());
        assert_eq!(loaded.economy.balance().to_bits(),economy.balance().to_bits());
        let LoadedCompactAuthority::Host(loaded_host)=&loaded.authority else{panic!("actual compact Host role");};
        assert_eq!(loaded.authority.compact_replica_metadata().unwrap(),Some(host.compact_metadata().unwrap()));
        assert!(loaded.authority.surface().is_compact());
        assert_eq!(loaded_host.compact_metadata().unwrap(),host.compact_metadata().unwrap());
        assert_eq!(loaded_host.surface().compact_snapshot(limits()).unwrap(),host.surface().compact_snapshot(limits()).unwrap());
        let read=capture_compact_tool_only(&context,loaded_host.surface(),&loaded.economy,&loaded.story,Some(loaded_host),None,false).unwrap();
        assert_eq!(encode_compact_checkpoint(&read,limits(),MAX_COMPACT_CHECKPOINT_BYTES).unwrap(),bytes);
        let mut wrong=bytes.clone();wrong[36..44].copy_from_slice(&u64::MAX.to_le_bytes());recalc(&mut wrong);
        assert!(decode_compact_checkpoint(&wrong,&context,false,expect,limits(),MAX_COMPACT_CHECKPOINT_BYTES).is_err());
        let mut wrong=bytes.clone();wrong[12..20].copy_from_slice(&actual_profile.wrapping_add(1).to_le_bytes());recalc(&mut wrong);
        assert!(decode_compact_checkpoint(&wrong,&context,false,expect,limits(),MAX_COMPACT_CHECKPOINT_BYTES).is_err());
        let mut wrong=bytes.clone();wrong[10]=1;recalc(&mut wrong);
        assert!(decode_compact_checkpoint(&wrong,&context,false,expect,limits(),MAX_COMPACT_CHECKPOINT_BYTES).is_err());
        assert!(decode_compact_checkpoint(&bytes,&context,false,CheckpointExpectation::solo(),limits(),MAX_COMPACT_CHECKPOINT_BYTES).is_err());
        assert!(decode_compact_checkpoint(&bytes,&context,false,expect,limits(),bytes.len()-1).is_err());
        assert!(encode_compact_checkpoint(&read,limits(),bytes.len()-1).is_err());
    }
}
