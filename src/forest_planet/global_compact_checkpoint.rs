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

pub const COMPACT_CHECKPOINT_EXTENSION:&str="forest-globe-compact-checkpoint";
const MAGIC:[u8;8]=*b"FRGLBCM1";
// Separate inner magic: a standalone tool-only parser can never accept
// an extended paid wallet just because the physical Frost codec is shared.
const EXTENDED_CORE_MAGIC:[u8;8]=*b"FRCMEXT1";
// New explicit extended Host inner role, never recognized by the historical
// compact Solo or direct tool-only decoder. Same bounded section grammar.
const EXTENDED_HOST_CORE_MAGIC:[u8;8]=*b"FRCMEXH1";
const SCHEMA:u16=1;
const HEADER:usize=84;
const CHECKSUM_AT:usize=76;
const MAX_WALLET_META_BYTES:usize=64*1024;
const NET_HEADER:usize=24;
const PEER_BYTES:usize=24;
const MAX_NET_BYTES:usize=NET_HEADER+MAX_PEERS*PEER_BYTES;
pub const MAX_COMPACT_CHECKPOINT_BYTES:usize=HEADER+MAX_WALLET_META_BYTES+MAX_STORY_BYTES
    +MAX_NET_BYTES+MAX_OBJECT_BYTES+MAX_COMPACT_FROST_CODEC_BYTES;
// New explicit metadata-only inner frame. Old compact FRCMEXT1/FRCMEXH1
// parser sizes, bytes and caps are unchanged. The last header slot is the
// actual epoch, NOT a total ground payload length. Ground follows as a
// separate complete bounded-frame FRPGF001 stream in the selected file.
const PAGED_SOLO_META_MAGIC:[u8;8]=*b"FRPGCM01";
const PAGED_HOST_META_MAGIC:[u8;8]=*b"FRPGCH01";
pub(crate) const MAX_PAGED_CORE_METADATA_BYTES:usize=HEADER+MAX_WALLET_META_BYTES+MAX_STORY_BYTES+MAX_NET_BYTES+MAX_OBJECT_BYTES;


#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
struct WalletMetadata{world:ForestWorldIdentity,wallet:ForestWallet}
/// Borrowed current exact capture. It cannot coexist with mutation of the
/// very same FrostSurface and never clones its full state.
pub struct CompactCheckpointRead<'a>{
    metadata:WalletMetadata,area:CompactPaidArea,story:StorySnapshot,
    network:Option<NetworkFrontier>,objects:Option<ObjectMarkSnapshot>,
    profile:u64,source:u64,configured:bool,extended:bool,frost:&'a FrostSurface,
}
/// Decoded and physically validated detached state. One actual compact
/// surface is owned by the prepared restore; no separate replica mask.
pub struct CompactGlobalCheckpoint{
    prepared:PreparedGlobalRestore,metadata:WalletMetadata,area:CompactPaidArea,
    story:GlobalStoryAdapter,network:Option<NetworkFrontier>,objects:GlobalObjectMarks,
    profile:u64,source:u64,configured:bool,extended:bool,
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
    compact_checkpoint_profile_for_frost(base,crate::thaw::COMPACT_FROST_SNAPSHOT_VERSION)
}
pub fn compact_checkpoint_profile_for_frost(base:u64,frost_version:u16)->Result<u64,String>{
    if !matches!(frost_version,crate::thaw::COMPACT_FROST_SNAPSHOT_VERSION|crate::thaw::WIDE_COMPACT_FROST_SNAPSHOT_VERSION){return Err("unknown compact Frost profile version".into());}
    if base==0{return Err("missing actual base authority profile".into());}
    let mut bytes=b"ForestSurfaceV1/compact-checkpoint-profile-v1\0".to_vec();
    bytes.extend(base.to_le_bytes());bytes.extend(SCHEMA.to_le_bytes());
    bytes.extend(COMPACT_REPLICA_VERSION.to_le_bytes());
    bytes.extend(frost_version.to_le_bytes());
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
    let terrain=context.profile.recreate_terrain()?;
    if context.profile.rebuild(&terrain,context.layout)?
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
        ||!context.profile.matches_frost_geometry(frost)||metadata.wallet.sandbox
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
    capture_compact_inner(context,frost,economy,story,host,objects,configured,None)
}
/// Only the separately selected typed extended owner can publish this core
/// inside its own paid-ledger envelope. Never callable by a public standalone
/// tool-only writer/restore. This historical inner role is Solo-only.
pub(crate) fn capture_compact_extended_core<'a>(
    context:&CheckpointContext<'_>,frost:&'a FrostSurface,economy:&ForestEconomy,
    story:&GlobalStoryAdapter,objects:Option<ObjectMarkSnapshot>,configured:bool,expected_profile:u64,
)->Result<CompactCheckpointRead<'a>,String>{
    capture_compact_inner(context,frost,economy,story,None,objects,configured,Some(expected_profile))
}
/// Exact independently selected typed Extended Host envelope only. The
/// same borrowed authoritative compact FrostHost supplies the real peer
/// frontier and compensated paid bits, never a reconstructed leaf snapshot.
/// The outer typed ledger remains required for spend validation.
pub(crate) fn capture_compact_extended_host_core<'a>(
    context:&CheckpointContext<'_>,frost:&'a FrostSurface,economy:&ForestEconomy,
    story:&GlobalStoryAdapter,host:&FrostHost,objects:Option<ObjectMarkSnapshot>,
    configured:bool,expected_profile:u64,
)->Result<CompactCheckpointRead<'a>,String>{
    capture_compact_inner(context,frost,economy,story,Some(host),objects,configured,Some(expected_profile))
}
fn capture_compact_inner<'a>(
    context:&CheckpointContext<'_>,frost:&'a FrostSurface,economy:&ForestEconomy,
    story:&GlobalStoryAdapter,host:Option<&FrostHost>,objects:Option<ObjectMarkSnapshot>,
    configured:bool,extension_profile:Option<u64>,
)->Result<CompactCheckpointRead<'a>,String>{
    let terrain=context_terrain(context)?;
    let area=CompactPaidArea::from_bits(economy.compact_paid_area_bits()
        .ok_or("actual compact economy not selected")?)?;
    let(wallet,_)=capture_wallet_metadata(economy,configured)?;
    let extended=extension_profile.is_some();
    let profile=if let Some(profile)=extension_profile{
        if profile==0{return Err("compact extended core requires exact selected authority identity".into());}
        profile
    }else{
        let owned:Vec<_>=(0..economy.tools().len()).filter(|&i|economy.is_owned(i)).collect();
        tool_only(economy,&wallet,&owned,economy.selected_index())?;
        compact_checkpoint_profile_for_frost(global_checkpoint_network_profile(context.profile,economy,context.story_settings)?,context.profile.compact_snapshot_version())?
    };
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
    Ok(CompactCheckpointRead{metadata,area,story:snapshot,network,objects,profile,source,configured,extended,frost})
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
    if read.extended{return Err("compact external wallet requires actual typed extended envelope".into());}
    encode_compact_core(read,limits,max_bytes)
}
pub(crate) fn encode_compact_extended_core(read:&CompactCheckpointRead<'_>,limits:CompactFrostLimits,max_bytes:usize)->Result<Vec<u8>,String>{
    if !read.extended||read.network.is_some(){return Err("compact extended envelope requires actual selected Solo core".into());}
    encode_compact_core(read,limits,max_bytes)
}
pub(crate) fn encode_compact_extended_host_core(read:&CompactCheckpointRead<'_>,limits:CompactFrostLimits,max_bytes:usize)->Result<Vec<u8>,String>{
    if !read.extended||read.network.is_none(){return Err("compact extended Host envelope requires actual selected Host core".into());}
    encode_compact_core(read,limits,max_bytes)
}
fn encode_compact_core(read:&CompactCheckpointRead<'_>,limits:CompactFrostLimits,max_bytes:usize)->Result<Vec<u8>,String>{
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
    let magic=if read.extended&&read.network.is_some(){EXTENDED_HOST_CORE_MAGIC}
        else if read.extended{EXTENDED_CORE_MAGIC}else{MAGIC};
    out.extend(magic);out.extend(SCHEMA.to_le_bytes());out.extend((read.configured as u16).to_le_bytes());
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
    decode_compact_core(bytes,context,configured,expectation,limits,max_bytes,None)
}
/// Decode precisely the same actual physical core against the independently
/// selected opaque extended profile. This is a detached payload, not a
/// spend authorization or a publishable wallet.
pub(crate) fn decode_compact_extended_core(
    bytes:&[u8],context:&CheckpointContext<'_>,configured:bool,
    expectation:CheckpointExpectation,limits:CompactFrostLimits,max_bytes:usize,expected_profile:u64,
)->Result<CompactGlobalCheckpoint,String>{
    if expected_profile==0||!matches!(expectation.authority,AuthorityExpectation::Solo){
        return Err("compact extended core requires exact selected Solo expectation".into());
    }
    decode_compact_core(bytes,context,configured,expectation,limits,max_bytes,Some(expected_profile))
}
/// New explicit Host-only inner read. The caller must independently verify
/// the real typed outer profile; this detached payload never authorizes
/// external spending or mutates a live wallet/replica.
pub(crate) fn decode_compact_extended_host_core(
    bytes:&[u8],context:&CheckpointContext<'_>,configured:bool,
    expectation:CheckpointExpectation,limits:CompactFrostLimits,max_bytes:usize,expected_profile:u64,
)->Result<CompactGlobalCheckpoint,String>{
    if expected_profile==0||!matches!(expectation.authority,AuthorityExpectation::Host(_)){
        return Err("compact extended Host core requires exact selected Host expectation".into());
    }
    decode_compact_core(bytes,context,configured,expectation,limits,max_bytes,Some(expected_profile))
}
fn decode_compact_core(
    bytes:&[u8],context:&CheckpointContext<'_>,configured:bool,expectation:CheckpointExpectation,
    limits:CompactFrostLimits,max_bytes:usize,extension_profile:Option<u64>,
)->Result<CompactGlobalCheckpoint,String>{
    let extended=extension_profile.is_some();
    let magic=if extended&&matches!(expectation.authority,AuthorityExpectation::Host(_)){EXTENDED_HOST_CORE_MAGIC}
        else if extended{EXTENDED_CORE_MAGIC}else{MAGIC};
    let limit=max_bytes.min(MAX_COMPACT_CHECKPOINT_BYTES);
    if bytes.len()<HEADER||bytes.len()>limit||bytes[..8]!=magic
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
    let economy=if configured||extended{ForestEconomy::load_for_extended(context.asset_root,configured)?}
        else{ForestEconomy::load(context.asset_root,false)?};
    let actual=if let Some(profile)=extension_profile{profile}else{
        compact_checkpoint_profile_for_frost(global_checkpoint_network_profile(context.profile,&economy,context.story_settings)?,context.profile.compact_snapshot_version())?
    };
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
    let frost=decode_compact_frost(&bytes[ends[4]..ends[5]],metadata.world.radius_m,context.profile.face_resolution(),
        limits,limit-ends[4])?;
    validate_physical(context,&metadata,area,&frost,&snapshot,configured,source)?;
    validate_network(network.as_ref(),profile,source,area,&frost,expectation)?;
    let story=GlobalStoryAdapter::restore_host(context.layout,&frost,context.story_settings,
        snapshot,metadata.wallet.paid_area_m2).map_err(|e|e.to_string())?;
    if story.last_source_sequence()!=source{return Err("compact story source frontier mismatch".into());}
    let objects=restore_objects(context.layout,&terrain,object_snapshot.as_ref())?;
    let prepared=prepare_compact_global_wallet(context.profile,frost,&metadata.wallet,economy,configured)?;
    if !extended{tool_only(&prepared.economy,&metadata.wallet,&prepared.owned,prepared.selected)?;}
    Ok(CompactGlobalCheckpoint{prepared,metadata,area,story,network,objects,profile,source,configured,extended})
}

fn paged_binding(read:&CompactCheckpointRead<'_>,world:WorldIdentity)->Result<crate::thaw::PagedFrostBinding,String>{
    if !read.extended||world.epoch==0||world.profile!=read.profile
        ||read.network.as_ref().is_some_and(|n|n.world!=world||n.sequence!=read.source){
        return Err("paged core needs actual selected extended world/source".into());
    }
    let bits=read.area.bits();
    Ok(crate::thaw::PagedFrostBinding{epoch:world.epoch,profile:world.profile,source:read.source,
        paid_value_bits:bits.0,paid_correction_bits:bits.1})
}
/// Only bounded non-ground metadata. Wallet, original object/story rows and
/// peer sequence retain all existing actual validation on read; no scalar
/// snapshot or caller-authored raw amount is accepted here.
pub(crate) fn encode_paged_extended_core_metadata(read:&CompactCheckpointRead<'_>,world:WorldIdentity)->Result<Vec<u8>,String>{
    let binding=paged_binding(read,world)?;
    if read.objects.is_some(){return Err("paged core requires separate actual paged object stream".into());}
    let wallet=postcard::to_stdvec(&read.metadata).map_err(|e|e.to_string())?;
    let story=postcard::to_stdvec(&read.story).map_err(|e|e.to_string())?;
    let network=encode_net(read.network.as_ref())?;
    let objects:Vec<u8>=Vec::new();
    if wallet.is_empty()||wallet.len()>MAX_WALLET_META_BYTES||story.is_empty()||story.len()>MAX_STORY_BYTES
        ||network.len()>MAX_NET_BYTES||objects.len()>MAX_OBJECT_BYTES{
        return Err("paged core metadata bounds".into());
    }
    let total=HEADER+wallet.len()+story.len()+network.len()+objects.len();
    let mut out=Vec::with_capacity(total);
    out.extend(if read.network.is_some(){PAGED_HOST_META_MAGIC}else{PAGED_SOLO_META_MAGIC});
    out.extend(SCHEMA.to_le_bytes());out.extend((read.configured as u16).to_le_bytes());
    for v in [read.profile,read.source,binding.paid_correction_bits,wallet.len()as u64,story.len()as u64,
        network.len()as u64,objects.len()as u64,world.epoch,0]{out.extend(v.to_le_bytes());}
    out.extend(wallet);out.extend(story);out.extend(network);out.extend(objects);
    let sum=frame_sum(&out);out[CHECKSUM_AT..HEADER].copy_from_slice(&sum.to_le_bytes());Ok(out)
}
pub(crate) fn write_paged_extended_ground(read:&CompactCheckpointRead<'_>,world:WorldIdentity,w:&mut dyn std::io::Write)->Result<(),String>{
    crate::thaw::write_paged_frost(w,read.frost,paged_binding(read,world)?)
}
pub(crate) fn verify_paged_extended_ground(read:&CompactCheckpointRead<'_>,world:WorldIdentity,r:&mut dyn std::io::Read)->Result<(),String>{
    crate::thaw::verify_paged_frost_against(r,paged_binding(read,world)?,read.frost)
}
/// Explicit new actual selected outer profile and role must have been
/// chosen first. Decode each ground page into one detached sparse owner,
/// then independently prove real physical ledger, regional/story/source,
/// full object rows and paid bits before allowing typed external restore.
pub(crate) fn decode_paged_extended_core(
    bytes:&[u8],ground:&mut dyn std::io::Read,context:&CheckpointContext<'_>,configured:bool,
    expectation:CheckpointExpectation,world:WorldIdentity,
)->Result<CompactGlobalCheckpoint,String>{
    let host=matches!(expectation.authority,AuthorityExpectation::Host(_));
    let magic=if host{PAGED_HOST_META_MAGIC}else{PAGED_SOLO_META_MAGIC};
    if world.epoch==0||world.profile==0||bytes.len()<HEADER||bytes.len()>MAX_PAGED_CORE_METADATA_BYTES
        ||bytes[..8]!=magic||u16::from_le_bytes(bytes[8..10].try_into().unwrap())!=SCHEMA
        ||u16::from_le_bytes(bytes[10..12].try_into().unwrap())!=configured as u16{
        return Err("foreign paged core metadata/role/capability".into());
    }
    let(profile,source)=(at64(bytes,12),at64(bytes,20));
    if profile!=world.profile||at64(bytes,68)!=world.epoch||source<expectation.minimum_source_sequence
        ||matches!(expectation.authority,AuthorityExpectation::Host(Some(w))if w!=world){
        return Err("foreign paged actual epoch/profile/source".into());
    }
    let mut ends=[HEADER;5];
    for(i,limit) in [MAX_WALLET_META_BYTES,MAX_STORY_BYTES,MAX_NET_BYTES,MAX_OBJECT_BYTES].into_iter().enumerate(){
        let n=usize::try_from(at64(bytes,36+8*i)).map_err(|_|"paged metadata size overflow")?;
        if n>limit||i<2&&n==0{return Err("paged core metadata bounds".into());}
        ends[i+1]=ends[i].checked_add(n).ok_or("paged metadata size overflow")?;
    }
    if ends[4]!=bytes.len()||at64(bytes,CHECKSUM_AT)!=frame_sum(bytes){
        return Err("paged metadata exact length/checksum differs".into());
    }
    let _terrain=context_terrain(context)?;
    let economy=ForestEconomy::load_for_extended(context.asset_root,configured)?;
    let metadata:WalletMetadata=postcard_exact(&bytes[ends[0]..ends[1]],"paged wallet metadata")?;
    metadata.world.validate()?;
    if &metadata.world!=context.profile.identity()||metadata.wallet.sandbox{return Err("foreign paged wallet world/role".into());}
    let _=ForestWalletCatalog::validate_wallet(&metadata.wallet,configured)?;
    let area=CompactPaidArea::from_bits((metadata.wallet.paid_area_m2.to_bits(),at64(bytes,28)))?;
    let network=decode_net(&bytes[ends[2]..ends[3]],source,profile,expectation)?;
    if network.as_ref().is_some_and(|n|n.world!=world)||host!=network.is_some(){return Err("foreign paged network role/world".into());}
    let snapshot:StorySnapshot=postcard_exact(&bytes[ends[1]..ends[2]],"paged story")?;
    if ends[3]!=ends[4]{return Err("paged core cannot embed historical object snapshot".into());}
    let bits=area.bits();
    let frost=crate::thaw::read_paged_frost(ground,crate::thaw::PagedFrostBinding{epoch:world.epoch,profile,source,
        paid_value_bits:bits.0,paid_correction_bits:bits.1},metadata.world.radius_m,context.profile.face_resolution())?;
    validate_physical(context,&metadata,area,&frost,&snapshot,configured,source)?;
    validate_network(network.as_ref(),profile,source,area,&frost,expectation)?;
    let story=GlobalStoryAdapter::restore_host(context.layout,&frost,context.story_settings,snapshot,metadata.wallet.paid_area_m2).map_err(|e|e.to_string())?;
    if story.last_source_sequence()!=source{return Err("paged story source frontier mismatch".into());}
    let objects=GlobalObjectMarks::new_paged();
    let prepared=prepare_compact_global_wallet(context.profile,frost,&metadata.wallet,economy,configured)?;
    Ok(CompactGlobalCheckpoint{prepared,metadata,area,story,network,objects,profile,source,configured,extended:true})
}

/// Only the same detached paged envelope can install the separately
/// sealed actual original object rows; old snapshot parsers cannot use it.
pub(crate) fn attach_paged_extended_objects(cp:&mut CompactGlobalCheckpoint,objects:GlobalObjectMarks)->Result<(),String>{
    let prior=cp.objects.pin_paged_cut().map_err(|e|format!("{e:?}"))?;
    if !cp.extended||!objects.is_paged()||prior.count()!=0||prior.revision()!=0{
        return Err("foreign or already attached actual paged object stream".into());
    }
    cp.objects=objects;Ok(())
}
pub(crate) fn paged_extended_objects(cp:&CompactGlobalCheckpoint)->Result<&GlobalObjectMarks,String>{
    if !cp.extended||!cp.objects.is_paged(){return Err("actual paged object rows unavailable".into());}
    Ok(&cp.objects)
}
fn detach_checked_wallet(checkpoint:&CompactGlobalCheckpoint)->Result<ForestEconomy,String>{
    if checkpoint.extended{return Err("compact external wallet requires actual typed ledger proof".into());}
    let p=&checkpoint.prepared;let w=&checkpoint.metadata.wallet;
    tool_only(&p.economy,w,&p.owned,p.selected)?;
    let economy=p.economy.detached_compact_tool_restore(checkpoint.area.bits(),w.spent,&p.owned,p.selected)?;
    let(actual,_)=capture_wallet_metadata(&economy,checkpoint.configured)?;
    if &actual!=w||economy.compact_paid_area_bits()!=Some(checkpoint.area.bits()){
        return Err("compact actual tool-only wallet recapture differs".into());
    }
    Ok(economy)
}
fn expectation_for(read:&CompactCheckpointRead<'_>,minimum:u64)->CheckpointExpectation{
    let mut expect=read.network.as_ref().map_or_else(CheckpointExpectation::solo,
        |n|CheckpointExpectation::host(Some(n.world),minimum));
    expect.minimum_source_sequence=minimum;expect
}
fn checked_story(cp:&CompactGlobalCheckpoint)->Result<StorySnapshot,String>{
    cp.story.checkpoint(&cp.prepared.frost,cp.area.value()).map_err(|e|e.to_string())
}
fn object_snapshot(cp:&CompactGlobalCheckpoint)->Option<ObjectMarkSnapshot>{
    let snapshot=cp.objects.snapshot();
    (!snapshot.entries.is_empty()||cp.extended&&snapshot.revision!=0).then_some(snapshot)
}
struct SuccessorRead<'a>{
    metadata:&'a WalletMetadata,area:CompactPaidArea,story:&'a StorySnapshot,
    network:Option<&'a NetworkFrontier>,objects:Option<&'a ObjectMarkSnapshot>,
    profile:u64,source:u64,configured:bool,extended:bool,frost:&'a FrostSurface,
}
fn live_successor_read<'a>(read:&'a CompactCheckpointRead<'_>)->SuccessorRead<'a>{
    SuccessorRead{metadata:&read.metadata,area:read.area,story:&read.story,network:read.network.as_ref(),
        objects:read.objects.as_ref(),profile:read.profile,source:read.source,configured:read.configured,extended:read.extended,frost:read.frost}
}
fn detached_successor_read<'a>(
    cp:&'a CompactGlobalCheckpoint,story:&'a StorySnapshot,objects:Option<&'a ObjectMarkSnapshot>,
)->SuccessorRead<'a>{
    SuccessorRead{metadata:&cp.metadata,area:cp.area,story,network:cp.network.as_ref(),objects,
        profile:cp.profile,source:cp.source,configured:cp.configured,extended:cp.extended,frost:&cp.prepared.frost}
}
fn compare_successor(a:SuccessorRead<'_>,b:SuccessorRead<'_>)->Result<(),String>{
    let old=&a.metadata.wallet;let new=&b.metadata.wallet;
    let old_catalog=ForestWalletCatalog::validate_wallet(old,a.configured)?;
    let new_catalog=ForestWalletCatalog::validate_wallet(new,b.configured)?;
    if a.profile!=b.profile||a.configured!=b.configured||a.extended!=b.extended||a.metadata.world!=b.metadata.world
        ||a.source>b.source||old.sandbox!=new.sandbox
        ||old.starting_balance.to_bits()!=new.starting_balance.to_bits()
        ||old.money_per_m2.to_bits()!=new.money_per_m2.to_bits()
        ||a.area.value()>b.area.value()||old.spent>new.spent
        ||old_catalog==ForestWalletCatalog::ConfiguredV2&&new_catalog!=old_catalog
        ||old.owned_tools.iter().any(|id|new.owned_tools.binary_search(id).is_err())
    {
        return Err("refusing compact checkpoint world/source/wallet/catalog rollback".into());
    }
    // Actual canonical compact shape, not geometric samples, hash equality
    // or an expanded list of formerly-clear leaf tiles.
    a.frost.validate_compact_successor(b.frost)?;
    let same_mask=b.frost.validate_compact_successor(a.frost).is_ok();
    if a.source==b.source&&!same_mask||same_mask&&!a.area.same_bits(b.area){
        return Err("compact checkpoint changed mask on same source or paid bits on unchanged mask".into());
    }
    a.story.regions.validate_compact_successor(&b.story.regions,same_mask).map_err(|e|e.to_string())?;
    let old=&a.story.progression;let new=&b.story.progression;
    if old.config!=new.config||old.planet_thawed.0>new.planet_thawed.0
        ||a.source==b.source&&a.story!=b.story||same_mask&&old!=new
        ||old.villages.iter().any(|v|new.villages.iter().find(|w|w.id==v.id)
            .is_none_or(|w|w.thawed_area.0<v.thawed_area.0))
        ||old.earned.iter().any(|r|!new.earned.contains(r)){
        return Err("refusing compact checkpoint story/milestone rollback or zero-area change".into());
    }
    validate_object_successor(a.objects,b.objects)?;
    match(a.network,b.network){
        (None,None)=>{},
        (Some(a),Some(b))if a.version==b.version&&a.world==b.world&&a.sequence<=b.sequence=>{
            if a.peers.iter().any(|p|b.peers.binary_search_by_key(&p.peer,|q|q.peer).ok().is_none_or(|i|{
                let q=&b.peers[i];q.session<p.session||q.session==p.session&&q.sequence<p.sequence
            })){return Err("refusing compact checkpoint peer/session rollback".into());}
        }
        _=>return Err("refusing compact checkpoint role/world/epoch rollback".into()),
    }
    Ok(())
}
/// Both sides are detached, exactly decoded and independently physically
/// verified compact checkpoints. No way to pass arbitrary debt or scalar
/// snapshots through this typed comparison.
pub fn validate_compact_checkpoint_successor(old:&CompactGlobalCheckpoint,new:&CompactGlobalCheckpoint)->Result<(),String>{
    if old.extended||new.extended{return Err("compact extended successor also needs typed ledger monotonicity".into());}
    compare_compact_core_successor(old,new)
}
pub(crate) fn validate_compact_extended_core_successor(old:&CompactGlobalCheckpoint,new:&CompactGlobalCheckpoint)->Result<(),String>{
    if !old.extended||!new.extended{return Err("foreign compact extended core successor".into());}
    compare_compact_core_successor(old,new)
}
fn compare_compact_core_successor(old:&CompactGlobalCheckpoint,new:&CompactGlobalCheckpoint)->Result<(),String>{
    let a=checked_story(old)?;let b=checked_story(new)?;
    let ao=object_snapshot(old);let bo=object_snapshot(new);
    compare_successor(detached_successor_read(old,&a,ao.as_ref()),detached_successor_read(new,&b,bo.as_ref()))
}
fn validate_read_successor(old:&CompactCheckpointRead<'_>,new:&CompactGlobalCheckpoint)->Result<(),String>{
    if old.extended||new.extended{return Err("compact extended successor also needs typed ledger monotonicity".into());}
    compare_read_successor(old,new)
}
/// Monotone previous actual file against the immutable live candidate.
pub(crate) fn validate_compact_extended_previous_to_read(old:&CompactGlobalCheckpoint,new:&CompactCheckpointRead<'_>)->Result<(),String>{
    if !old.extended||!new.extended{return Err("foreign paged extended core successor".into());}
    if !old.objects.is_paged()||new.objects.is_some(){return Err("paged ground successor needs separate actual object proof".into());}
    let story=checked_story(old)?;
    compare_successor(detached_successor_read(old,&story,None),live_successor_read(new))
}
pub(crate) fn validate_paged_extended_read_successor(old:&CompactCheckpointRead<'_>,new:&CompactGlobalCheckpoint)->Result<(),String>{
    if !old.extended||!new.extended||old.objects.is_some()||!new.objects.is_paged(){
        return Err("foreign paged ground successor; object proof must remain separate".into());
    }
    let story=checked_story(new)?;
    compare_successor(live_successor_read(old),detached_successor_read(new,&story,None))
}
pub(crate) fn validate_compact_extended_read_successor(old:&CompactCheckpointRead<'_>,new:&CompactGlobalCheckpoint)->Result<(),String>{
    if !old.extended||!new.extended{return Err("foreign compact extended live core successor".into());}
    compare_read_successor(old,new)
}
fn compare_read_successor(old:&CompactCheckpointRead<'_>,new:&CompactGlobalCheckpoint)->Result<(),String>{
    let b=checked_story(new)?;let bo=object_snapshot(new);
    compare_successor(live_successor_read(old),detached_successor_read(new,&b,bo.as_ref()))
}
pub(crate) fn validate_compact_extended_encoded_capture(read:&CompactCheckpointRead<'_>,decoded:&CompactGlobalCheckpoint)->Result<(),String>{
    if !read.extended||!decoded.extended{return Err("foreign compact extended encoded core".into());}
    validate_encoded_capture(read,decoded)
}
fn validate_encoded_capture(read:&CompactCheckpointRead<'_>,decoded:&CompactGlobalCheckpoint)->Result<(),String>{
    // Exact roundtrip of the candidate being published, not merely a
    // successful decoder or equal total paid area.
    if decoded.profile!=read.profile||decoded.source!=read.source||decoded.configured!=read.configured||decoded.extended!=read.extended
        ||decoded.metadata!=read.metadata||!decoded.area.same_bits(read.area)
        ||decoded.network!=read.network||object_snapshot(decoded)!=read.objects
        ||checked_story(decoded)?!=read.story{
        return Err("compact encoded candidate differs from actual capture".into());
    }
    read.frost.validate_compact_successor(&decoded.prepared.frost)?;
    decoded.prepared.frost.validate_compact_successor(read.frost)?;
    Ok(())
}

/// Load only the explicit compact extension with its distinct magic/schema.
/// A cold caller supplies actual expected authority and minimum frontier.
pub fn load_compact_checkpoint(path:&Path,context:&CheckpointContext<'_>,configured:bool,
    expectation:CheckpointExpectation,limits:CompactFrostLimits,max_bytes:usize,
)->Result<LoadedCompactGlobalCheckpoint,String>{
    let bytes=read_checkpoint_bytes_for_extension(path,max_bytes.min(MAX_COMPACT_CHECKPOINT_BYTES),COMPACT_CHECKPOINT_EXTENSION)?;
    let loaded=decode_compact_checkpoint(&bytes,context,configured,expectation,limits,max_bytes)?;
    restore_compact_tool_only(loaded)
}
/// Warm load from the last trusted actual capture. No legacy Snapshot is
/// materialized and a checkpoint with an identical mask cannot replace
/// compensated frontier bits even when zero-area source commands elapsed.
pub fn load_compact_checkpoint_successor(path:&Path,context:&CheckpointContext<'_>,prior:&CompactCheckpointRead<'_>,
    limits:CompactFrostLimits,max_bytes:usize,
)->Result<LoadedCompactGlobalCheckpoint,String>{
    let bytes=read_checkpoint_bytes_for_extension(path,max_bytes.min(MAX_COMPACT_CHECKPOINT_BYTES),COMPACT_CHECKPOINT_EXTENSION)?;
    let next=decode_compact_checkpoint(&bytes,context,prior.configured,expectation_for(prior,prior.source),limits,max_bytes)?;
    validate_read_successor(prior,&next)?;
    restore_compact_tool_only(next)
}
pub fn write_compact_checkpoint(path:&Path,context:&CheckpointContext<'_>,read:&CompactCheckpointRead<'_>,
    limits:CompactFrostLimits,max_bytes:usize,
)->Result<(),String>{
    write_compact_inner(path,context,read,limits,max_bytes,true)
}
pub fn write_compact_checkpoint_new(path:&Path,context:&CheckpointContext<'_>,read:&CompactCheckpointRead<'_>,
    limits:CompactFrostLimits,max_bytes:usize,
)->Result<(),String>{
    write_compact_inner(path,context,read,limits,max_bytes,false)
}
fn write_compact_inner(path:&Path,context:&CheckpointContext<'_>,read:&CompactCheckpointRead<'_>,
    limits:CompactFrostLimits,max_bytes:usize,allow_existing:bool,
)->Result<(),String>{
    explicit_path_for_extension(path,COMPACT_CHECKPOINT_EXTENSION)?;
    let limit=max_bytes.min(MAX_COMPACT_CHECKPOINT_BYTES);
    let bytes=encode_compact_checkpoint(read,limits,limit)?;
    let candidate=decode_compact_checkpoint(&bytes,context,read.configured,expectation_for(read,read.source),limits,limit)?;
    validate_encoded_capture(read,&candidate)?;
    let _=detach_checked_wallet(&candidate)?;
    // Exactly the existing bounded atomic file primitive with its selected
    // *distinct* extension. It rechecks old bytes before replacement and
    // no-clobber creation. Legacy/extended wrapper behavior is unchanged.
    publish_validated_checkpoint_bytes_for_extension(path,&bytes,limit,allow_existing,COMPACT_CHECKPOINT_EXTENSION,|old_bytes|{
        let old=decode_compact_checkpoint(old_bytes,context,read.configured,expectation_for(read,0),limits,limit)?;
        let _=detach_checked_wallet(&old)?;
        validate_compact_checkpoint_successor(&old,&candidate)
    })
}

/// Publishable detached tool-only result. The actual configured catalog,
/// tool spend and same exact compensated paid area are restored directly;
/// external spend is specifically not accepted by this entry point.
pub fn restore_compact_tool_only(checkpoint:CompactGlobalCheckpoint)->Result<LoadedCompactGlobalCheckpoint,String>{
    let economy=detach_checked_wallet(&checkpoint)?;
    let CompactGlobalCheckpoint{prepared,area,story,network,objects,profile,source,..}=checkpoint;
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

/// The sibling typed extended envelope obtains read-only metadata and the
/// same actual detached candidate. No alternate balance or legacy mask.
impl CompactCheckpointRead<'_>{
    pub(crate) fn extended_wallet(&self)->Result<(&ForestWallet,(u64,u64)),String>{
        if !self.extended||self.network.is_some(){return Err("not an explicit compact extended Solo capture".into());}
        Ok((&self.metadata.wallet,self.area.bits()))
    }
    pub(crate) fn extended_host_wallet(&self)->Result<(&ForestWallet,(u64,u64),WorldIdentity),String>{
        if !self.extended{return Err("not an explicit compact extended Host capture".into());}
        let n=self.network.as_ref().ok_or("compact extended Host capture lacks real peer frontier")?;
        if n.sequence!=self.source||n.world.profile!=self.profile{return Err("foreign captured compact Host metadata".into());}
        Ok((&self.metadata.wallet,self.area.bits(),n.world))
    }
}
impl CompactGlobalCheckpoint{
    pub(crate) fn extended_core_parts(&self)->Result<(&PreparedGlobalRestore,&ForestWallet,(u64,u64),u64,u64),String>{
        if !self.extended||self.network.is_some(){return Err("not an explicit compact extended Solo candidate".into());}
        Ok((&self.prepared,&self.metadata.wallet,self.area.bits(),self.source,self.profile))
    }
    pub(crate) fn extended_host_core_parts(&self)->Result<(&PreparedGlobalRestore,&ForestWallet,(u64,u64),u64,u64,WorldIdentity),String>{
        if !self.extended{return Err("not an explicit compact extended Host candidate".into());}
        let n=self.network.as_ref().ok_or("compact extended Host candidate lacks real peer frontier")?;
        if n.sequence!=self.source||n.world.profile!=self.profile{return Err("foreign detached compact Host metadata".into());}
        Ok((&self.prepared,&self.metadata.wallet,self.area.bits(),self.source,self.profile,n.world))
    }
}
/// Finish only after the actual typed extended ledger has validated and
/// reconstructed the exact wallet. This method accepts no raw spend amount.
pub(crate) fn finish_compact_extended_core(cp:CompactGlobalCheckpoint,economy:ForestEconomy)->Result<LoadedCompactGlobalCheckpoint,String>{
    if !cp.extended||cp.network.is_some(){return Err("not an explicit compact extended Solo candidate".into());}
    let (actual,_)=capture_wallet_metadata(&economy,cp.configured)?;
    if actual!=cp.metadata.wallet||economy.compact_paid_area_bits()!=Some(cp.area.bits()){
        return Err("compact extended wallet recapture differs from actual persisted metadata".into());
    }
    cp.story.validate_confirmed_area(economy.area()).map_err(|e|e.to_string())?;
    let CompactGlobalCheckpoint{prepared,story,objects,profile,source,..}=cp;
    Ok(LoadedCompactGlobalCheckpoint{authority:LoadedCompactAuthority::Solo(prepared.frost),
        economy,story,source_sequence:source,authority_profile:profile,object_marks:objects})
}
/// Exact counterpart for the new role. Requires the complete reconstructed
/// real wallet from the typed outer ledger before consuming the one actual
/// detached Frost and restoring the existing compensated FrostHost. No
/// legacy snapshot, replay, second mask or raw external spending argument.
pub(crate) fn finish_compact_extended_host_core(cp:CompactGlobalCheckpoint,economy:ForestEconomy)
    ->Result<LoadedCompactGlobalCheckpoint,String>{
    if !cp.extended||cp.network.is_none(){return Err("not an explicit compact extended Host candidate".into());}
    let (actual,_)=capture_wallet_metadata(&economy,cp.configured)?;
    if actual!=cp.metadata.wallet||economy.compact_paid_area_bits()!=Some(cp.area.bits()){
        return Err("compact extended Host wallet recapture differs from actual persisted metadata".into());
    }
    cp.story.validate_confirmed_area(economy.area()).map_err(|e|e.to_string())?;
    let CompactGlobalCheckpoint{prepared,area,story,network,objects,profile,source,..}=cp;
    let n=network.ok_or("missing actual compact extended Host metadata")?;
    if n.sequence!=source||n.world.profile!=profile{return Err("foreign actual compact extended Host metadata".into());}
    let meta=CompactReplicaMeta{version:n.version,world:n.world,sequence:n.sequence,area,peers:n.peers};
    let host=FrostHost::restore_compact(meta,prepared.frost,n.world).map_err(|e|format!("compact extended Host restore: {e:?}"))?;
    if host.compact_paid_area().is_none_or(|a|a.bits()!=area.bits())||economy.compact_paid_area_bits()!=Some(area.bits()){
        return Err("restored compact extended Host/wallet exact frontier differs".into());
    }
    Ok(LoadedCompactGlobalCheckpoint{authority:LoadedCompactAuthority::Host(host),
        economy,story,source_sequence:source,authority_profile:profile,object_marks:objects})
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
    fn actual_compact_extended_host_inner_role_and_paid_frontier(){
        let root=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let (layout,profile,settings)=world();
        let context=CheckpointContext{profile,layout,story_settings:settings,asset_root:&root,sandbox:false};
        // Inner-frame fixture only; the selected native opaque V13 identity
        // and full typed external ledger are verified separately by the outer.
        let mut economy=ForestEconomy::load_for_extended(&root,true).unwrap();
        economy.enable_compact_paid_area().unwrap();
        let profile_token=global_checkpoint_network_profile(profile,&economy,settings).unwrap()^0x15;
        assert_ne!(profile_token,0);
        let world=WorldIdentity{epoch:17,profile:profile_token};
        let mut host=FrostHost::new_compact(world,FrostSurface::new_compact(R,FINE_FACE_RESOLUTION).unwrap()).unwrap();
        host.authorize_session(1,2).unwrap();host.authorize_session(2,7).unwrap();
        let mut story=GlobalStoryAdapter::new(layout,host.surface(),settings).unwrap();
        let center=layout.villages().iter().find(|v|v.is_homebase).unwrap().direction;
        let(pulse,_)=economy.server_pulse_profile(0).unwrap();
        let(result,before)=host.apply_with_before(AuthorizedThaw{world,id:CommandId{peer:2,session:7,sequence:1},
            center,radius_m:f64::from(pulse.radius_m),budget_m2:pulse.budget_m2}).unwrap();
        let HostResult::Accepted{delta,receipt:Some(receipt)}=result else{panic!("actual compact positive receipt");};
        let(a,b)=receipt.compact_frontier().unwrap();
        economy.record_compact_confirmed_receipt(receipt.into_area_m2(),a.bits(),b.bits()).unwrap();
        story.accept_host_delta_with_frontier(delta.sequence,host.surface(),&delta.frost,&before.unwrap(),economy.area()).unwrap();
        let read=capture_compact_extended_host_core(&context,host.surface(),&economy,&story,&host,None,true,profile_token).unwrap();
        // Same actual accepted Host receipt, wallet and regions through the
        // new paged core (outer selected identity tested independently).
        let metadata=encode_paged_extended_core_metadata(&read,world).unwrap();
        let mut ground=Vec::new();
        write_paged_extended_ground(&read,world,&mut ground).unwrap();
        verify_paged_extended_ground(&read,world,&mut std::io::Cursor::new(&ground)).unwrap();
        let paged=decode_paged_extended_core(&metadata,&mut std::io::Cursor::new(&ground),&context,true,
            CheckpointExpectation::host(Some(world),host.sequence()),world).unwrap();
        validate_compact_extended_encoded_capture(&read,&paged).unwrap();
        validate_compact_extended_previous_to_read(&paged,&read).unwrap();
        assert_eq!(paged.extended_host_core_parts().unwrap().5,world);
        assert!(decode_compact_extended_host_core(&metadata,&context,true,CheckpointExpectation::host(Some(world),0),
            limits(),MAX_COMPACT_CHECKPOINT_BYTES,profile_token).is_err());
        assert!(decode_paged_extended_core(&metadata,&mut std::io::Cursor::new(&ground[..ground.len()-1]),&context,true,
            CheckpointExpectation::host(Some(world),0),world).is_err());
        let bytes=encode_compact_extended_host_core(&read,limits(),MAX_COMPACT_CHECKPOINT_BYTES).unwrap();
        assert_eq!(&bytes[..8],&EXTENDED_HOST_CORE_MAGIC);
        assert!(encode_compact_extended_core(&read,limits(),MAX_COMPACT_CHECKPOINT_BYTES).is_err());
        assert!(encode_compact_checkpoint(&read,limits(),MAX_COMPACT_CHECKPOINT_BYTES).is_err());
        let expect=CheckpointExpectation::host(Some(world),host.sequence());
        assert!(decode_compact_extended_core(&bytes,&context,true,CheckpointExpectation::solo(),limits(),MAX_COMPACT_CHECKPOINT_BYTES,profile_token).is_err());
        assert!(decode_compact_extended_host_core(&bytes,&context,true,CheckpointExpectation::solo(),limits(),MAX_COMPACT_CHECKPOINT_BYTES,profile_token).is_err());
        assert!(decode_compact_checkpoint(&bytes,&context,true,expect,limits(),MAX_COMPACT_CHECKPOINT_BYTES).is_err());
        let restored=decode_compact_extended_host_core(&bytes,&context,true,expect,limits(),MAX_COMPACT_CHECKPOINT_BYTES,profile_token).unwrap();
        validate_compact_extended_encoded_capture(&read,&restored).unwrap();
        assert_eq!(restored.extended_host_core_parts().unwrap().5,world);
        assert!(restored.extended_core_parts().is_err());
        assert!(read.extended_wallet().is_err());
        // No external spend in this inner fixture: reconstruct the exact
        // actual tool-only wallet via existing detached arithmetic.
        let(p,w,bits,_,_,_)=restored.extended_host_core_parts().unwrap();
        let detached=p.economy.detached_compact_tool_restore(bits,w.spent,&p.owned,p.selected).unwrap();
        let loaded=finish_compact_extended_host_core(restored,detached).unwrap();
        assert_eq!(loaded.authority.compact_replica_metadata().unwrap(),Some(host.compact_metadata().unwrap()));
        assert_eq!(loaded.economy.compact_paid_area_bits(),economy.compact_paid_area_bits());
        assert_eq!(loaded.authority.surface().compact_snapshot(limits()).unwrap(),host.surface().compact_snapshot(limits()).unwrap());
        assert_eq!(loaded.economy.balance().to_bits(),economy.balance().to_bits());
    }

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

        // One explicit compact file, shared atomic no-clobber/replacement
        // primitive. Keep the prior actual read for the warm successor guard.
        let nonce=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir=std::env::temp_dir().join(format!("compact-checkpoint-{}-{nonce}",std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path=dir.join(format!("actual.{COMPACT_CHECKPOINT_EXTENSION}"));
        struct Cleanup{path:PathBuf,dir:PathBuf}
        impl Drop for Cleanup{fn drop(&mut self){let _=fs::remove_file(&self.path);let _=fs::remove_dir(&self.dir);}}
        let _cleanup=Cleanup{path:path.clone(),dir};
        write_compact_checkpoint_new(&path,&context,&read,limits(),MAX_COMPACT_CHECKPOINT_BYTES).unwrap();
        assert_eq!(fs::read(&path).unwrap(),bytes);
        assert!(write_compact_checkpoint_new(&path,&context,&read,limits(),MAX_COMPACT_CHECKPOINT_BYTES).is_err());
        assert!(read_checkpoint_bytes(&path,MAX_FILE_BYTES).is_err());
        let loaded=load_compact_checkpoint(&path,&context,false,expect,limits(),MAX_COMPACT_CHECKPOINT_BYTES).unwrap();
        assert_eq!(loaded.source_sequence,1);

        // A genuine accepted zero-area source, same canonical mask and
        // compensation, may advance only the actual source/frontier.
        let(result,before)=host.apply_with_before(AuthorizedThaw{
            world,id:CommandId{peer:1,session:1,sequence:2},center,radius_m:1.,budget_m2:0.
        }).unwrap();
        let HostResult::Accepted{delta,receipt:None}=result else{panic!("actual zero-area command");};
        story.accept_host_delta_with_frontier(delta.sequence,host.surface(),&delta.frost,&before.unwrap(),economy.area()).unwrap();
        let next=capture_compact_tool_only(&context,host.surface(),&economy,&story,Some(&host),None,false).unwrap();
        write_compact_checkpoint(&path,&context,&next,limits(),MAX_COMPACT_CHECKPOINT_BYTES).unwrap();
        let next_bytes=fs::read(&path).unwrap();
        assert!(write_compact_checkpoint(&path,&context,&read,limits(),MAX_COMPACT_CHECKPOINT_BYTES).is_err());
        assert_eq!(fs::read(&path).unwrap(),next_bytes);
        let warm=load_compact_checkpoint_successor(&path,&context,&read,limits(),MAX_COMPACT_CHECKPOINT_BYTES).unwrap();
        assert_eq!(warm.source_sequence,2);
        let old=decode_compact_checkpoint(&bytes,&context,false,expect,limits(),MAX_COMPACT_CHECKPOINT_BYTES).unwrap();
        let mut forgery=decode_compact_checkpoint(&next_bytes,&context,false,expect,limits(),MAX_COMPACT_CHECKPOINT_BYTES).unwrap();
        validate_compact_checkpoint_successor(&old,&forgery).unwrap();
        let c=if forgery.area.correction()!=0.{0.}else{forgery.area.value()*f64::EPSILON};
        forgery.area=CompactPaidArea::from_parts(forgery.area.value(),c).unwrap();
        assert!(!forgery.area.same_bits(old.area));
        assert!(validate_compact_checkpoint_successor(&old,&forgery).is_err());
    }
}
