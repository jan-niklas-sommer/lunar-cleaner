//! Explicit compact Extended Solo and separately selected Host checkpoint
//! envelopes. Reuse the one existing
//! typed external ledger/scene/time/research/garage validation and the one
//! physical compact Frost. No legacy empty mask or public raw-spend restore.
use super::*;
use crate::{
    global_checkpoint::{CompactCheckpointRead,CompactGlobalCheckpoint,LoadedCompactGlobalCheckpoint,
        MAX_COMPACT_CHECKPOINT_BYTES},
    replica::FrostHost,thaw::CompactFrostLimits,
    global_object_frost::{ObjectDiskBinding,write_paged_objects,read_paged_objects,
        verify_paged_objects_against,validate_paged_object_successor},
};

const MAGIC:[u8;8]=*b"FRGLBCEX";
const HOST_MAGIC:[u8;8]=*b"FRGLBCNH";
const HOST_V15_MAGIC:[u8;8]=*b"FRGLBCTP";
const HOST_HD_V16_MAGIC:[u8;8]=*b"FRGLBCHD";
const HOST_HD_COMBINED_V17_MAGIC:[u8;8]=*b"FRGLBC17";
const HOST_HD_COMBINED_GENERATOR_V19_MAGIC:[u8;8]=*b"FRGLBC19";
const HOST_HD_COMBINED_LOCAL_SPLIT_MAGIC:[u8;8]=*b"FRGLBCSL";
pub(crate) const COMPACT_EXTENDED_CHECKPOINT_EXTENSION:&str="forest-globe-compact-extended-checkpoint";
pub(crate) const COMPACT_EXTENDED_HOST_CHECKPOINT_EXTENSION:&str="forest-globe-compact-extended-host-checkpoint";
pub(crate) const COMPACT_EXTENDED_HOST_V15_CHECKPOINT_EXTENSION:&str="forest-globe-compact-extended-host-v15-checkpoint";
pub(crate) const COMPACT_EXTENDED_HOST_HD_V16_CHECKPOINT_EXTENSION:&str="forest-globe-compact-extended-host-hd-v16-checkpoint";
pub(crate) const COMPACT_EXTENDED_HOST_HD_COMBINED_V17_CHECKPOINT_EXTENSION:&str="forest-globe-compact-extended-host-hd-combined-v17-checkpoint";
pub(crate) const COMPACT_EXTENDED_HOST_HD_COMBINED_GENERATOR_V19_CHECKPOINT_EXTENSION:&str="forest-globe-compact-extended-host-hd-combined-generator-v19-checkpoint";
pub(crate) const COMPACT_EXTENDED_HOST_HD_COMBINED_LOCAL_SPLIT_CHECKPOINT_EXTENSION:&str="forest-globe-compact-extended-host-hd-combined-local-split-checkpoint";
pub(crate) const PAGED_EXTENDED_SOLO_EXTENSION:&str="forest-globe-paged-extended-solo-checkpoint";
pub(crate) const PAGED_EXTENDED_HOST_EXTENSION:&str="forest-globe-paged-extended-host-checkpoint";
pub(crate) const PAGED_EXTENDED_LOCAL_SPLIT_EXTENSION:&str="forest-globe-paged-extended-local-split-checkpoint";
/// Only the actual explicitly selected next candidate chooses this domain;
/// the old V17/V19/LocalSplit and Solo slot parsers are never auto-upgraded.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum PagedExtendedMode {Solo,Host,LocalSplit}
impl PagedExtendedMode{
    fn role(self)->CompactExtendedRole{match self{Self::Solo=>CompactExtendedRole::Solo,
        Self::Host=>CompactExtendedRole::HostHdCombinedGeneratorV19,Self::LocalSplit=>CompactExtendedRole::HostHdCombinedLocalSplit}}
    fn magic(self)->[u8;8]{match self{Self::Solo=>*b"FRGLPGS1",Self::Host=>*b"FRGLPGH1",Self::LocalSplit=>*b"FRGLPGL1"}}
    pub(crate) fn extension(self)->&'static str{match self{Self::Solo=>PAGED_EXTENDED_SOLO_EXTENSION,Self::Host=>PAGED_EXTENDED_HOST_EXTENSION,Self::LocalSplit=>PAGED_EXTENDED_LOCAL_SPLIT_EXTENSION}}
    fn expectation(self,world:Option<WorldIdentity>,minimum_source_sequence:u64)->CheckpointExpectation{
        match self{Self::Solo=>CheckpointExpectation{minimum_source_sequence,..CheckpointExpectation::solo()},
            _=>CheckpointExpectation::host(world,minimum_source_sequence)}
    }
}
/// Explicit role from the already selected actual capture or caller's
/// independent authority expectation, never inferred from untrusted bytes.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum CompactExtendedRole{Solo,Host,HostV15,HostHdV16,HostHdCombinedV17,HostHdCombinedGeneratorV19,HostHdCombinedLocalSplit}
impl CompactExtendedRole{
    fn host_selected(v15:bool,hd:bool)->Result<Self,String>{
        match (v15,hd){(false,false)=>Ok(Self::Host),(true,false)=>Ok(Self::HostV15),
            (false,true)=>Ok(Self::HostHdV16),(true,true)=>Err("conflicting selected compact Host roles".into())}
    }
    fn expected(expectation:CheckpointExpectation,v15:bool,hd:bool)->Result<Self,String>{
        match expectation.authority{
            AuthorityExpectation::Solo if !v15&&!hd=>Ok(Self::Solo),
            AuthorityExpectation::Solo=>Err("mandatory V15 topology or selected HD network has no Solo checkpoint role".into()),
            AuthorityExpectation::Host(_)=>Self::host_selected(v15,hd),
        }
    }
    fn host_profiles(profiles:&ExtendedProfiles)->Result<Self,String>{
        if profiles.local_split&&profiles.hd_combined_generator_network_selected(){Ok(Self::HostHdCombinedLocalSplit)}
        else if profiles.hd_combined_generator_network_selected(){Ok(Self::HostHdCombinedGeneratorV19)}
        else if profiles.hd_combined_network_selected(){Ok(Self::HostHdCombinedV17)}
        else{Self::host_selected(profiles.network_industry_topology_v15,profiles.network_hd_scene.is_some())}
    }
    fn expected_profiles(expectation:CheckpointExpectation,profiles:&ExtendedProfiles)->Result<Self,String>{
        if profiles.hd_combined_network_selected(){
            return match expectation.authority{AuthorityExpectation::Host(_)=>Self::host_profiles(profiles),_=>Err("combined HD V17/V19 has no Solo checkpoint role".into())};
        }
        Self::expected(expectation,profiles.network_industry_topology_v15,profiles.network_hd_scene.is_some())
    }
    fn magic(self)->[u8;8]{match self{Self::Solo=>MAGIC,Self::Host=>HOST_MAGIC,Self::HostV15=>HOST_V15_MAGIC,Self::HostHdV16=>HOST_HD_V16_MAGIC,Self::HostHdCombinedV17=>HOST_HD_COMBINED_V17_MAGIC,Self::HostHdCombinedGeneratorV19=>HOST_HD_COMBINED_GENERATOR_V19_MAGIC,Self::HostHdCombinedLocalSplit=>HOST_HD_COMBINED_LOCAL_SPLIT_MAGIC}}
    fn extension(self)->&'static str{match self{Self::Solo=>COMPACT_EXTENDED_CHECKPOINT_EXTENSION,Self::Host=>COMPACT_EXTENDED_HOST_CHECKPOINT_EXTENSION,
        Self::HostV15=>COMPACT_EXTENDED_HOST_V15_CHECKPOINT_EXTENSION,Self::HostHdV16=>COMPACT_EXTENDED_HOST_HD_V16_CHECKPOINT_EXTENSION,Self::HostHdCombinedV17=>COMPACT_EXTENDED_HOST_HD_COMBINED_V17_CHECKPOINT_EXTENSION,
        Self::HostHdCombinedGeneratorV19=>COMPACT_EXTENDED_HOST_HD_COMBINED_GENERATOR_V19_CHECKPOINT_EXTENSION,Self::HostHdCombinedLocalSplit=>COMPACT_EXTENDED_HOST_HD_COMBINED_LOCAL_SPLIT_CHECKPOINT_EXTENSION}}
    fn expectation(self,world:WorldIdentity,minimum:u64)->CheckpointExpectation{
        match self{
            Self::Solo=>CheckpointExpectation{minimum_source_sequence:minimum,..CheckpointExpectation::solo()},
            Self::Host|Self::HostV15|Self::HostHdV16|Self::HostHdCombinedV17|Self::HostHdCombinedGeneratorV19|Self::HostHdCombinedLocalSplit=>CheckpointExpectation::host(Some(world),minimum),
        }
    }
}
pub(crate) const MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES:usize=
    MAX_EXTENDED_BYTES-MAX_FILE_BYTES+MAX_COMPACT_CHECKPOINT_BYTES;
pub(crate) const COMPACT_EXTENDED_FROST_LIMITS:CompactFrostLimits=CompactFrostLimits{
    clear_runs:1_000_000,mixed_tiles:200_000,mixed_bytes:50*1024*1024,
};

/// Exact same selected V3/V4/V5 immutable terms, with a distinct explicit
/// compact Solo storage selector. No format inference from the input file.
pub(crate) fn validated_compact_extended_identity(
    context:&CheckpointContext<'_>,economy:&ForestEconomy,profiles:&ExtendedProfiles,
)->Result<ExtendedProfileIdentity,String>{
    if profiles.generator_terms().is_some()&&profiles.robot_track_profile().is_none(){return Err("selected generator requires actual original compact Solo track profile".into());}
    if profiles.robot_track_profile().is_some(){
        // New selected original-track identity can only enter this explicit
        // compact Solo constructor, never dense or compact network. The
        // same exact typed frozen terms are carried through every validator.
        if profiles.network_industry_topology_v15||profiles.network_hd_scene.is_some(){return Err("selected original robot tracks are Solo only".into());}
        validated_extended_identity_terms(context,economy,profiles)?.with_compact_solo_storage()
    }else{validated_extended_identity(context,economy,profiles)?.with_compact_solo_storage()}
}
/// Existing immutable actual extended terms, with separately selected
/// compact network identity. The current non-HD Host supports only domain
/// capabilities that already have a genuine network/owner witness. No
/// local-only station, geometry, storage or robot exception is manufactured.
pub(crate) fn validated_compact_extended_network_identity(
    context:&CheckpointContext<'_>,economy:&ForestEconomy,profiles:&ExtendedProfiles,
)->Result<ExtendedProfileIdentity,String>{
    if profiles.generator_terms().is_some()&&!profiles.hd_combined_generator_network_selected(){
        return Err("selected original gas generator requires exact explicit combined V19 network identity".into());
    }
    if profiles.hd_combined_network_selected(){
        let hd=profiles.network_hd_scene.as_ref().ok_or("actual combined HD scene missing")?;
        let station=profiles.station.as_ref().ok_or("actual combined original station missing")?;
        let jetpack=profiles.jetpack.ok_or("actual combined Jetpack terms missing")?;
        let base=validated_extended_identity_terms(context,economy,profiles)?.with_compact_network_storage()?;
        if let Some(generator)=profiles.generator_terms(){
            let selected=base.with_hd_combined_network_v19(&hd.frozen_bytes()?,hd.homebase_selection(),hd.tree_profile_tag(),
                station.frozen_bytes(),&jetpack.frozen_bytes(),&generator.frozen_identity_bytes()?)?;
            return if profiles.local_split{selected.with_local_split()}else{Ok(selected)};
        }
        return base.with_hd_combined_network_v17(&hd.frozen_bytes()?,hd.homebase_selection(),hd.tree_profile_tag(),station.frozen_bytes(),&jetpack.frozen_bytes());
    }
    if profiles.normal_scene.is_some()||profiles.station.is_some()||profiles.storage_power||profiles.jetpack.is_some(){
        return Err("compact Extended network cannot select unreplicated normal/Station/storage terms".into());
    }
    let compact=validated_extended_identity_terms(context,economy,profiles)?.with_compact_network_storage()?;
    match (profiles.network_industry_topology_v15,profiles.network_hd_scene.as_ref()){
        (false,None)=>Ok(compact),
        (true,None)=>compact.with_industry_topology_v15(),
        (false,Some(hd))=>compact.with_hd_network_scene_v16(&hd.frozen_bytes()?,hd.homebase_selection(),hd.tree_profile_tag()),
        (true,Some(_))=>Err("V15 industry and original HD network are distinct selected profiles".into()),
    }
}

/// Immutable paged identity derives exclusively from the independently
/// validated typed selected compact authority; no filename/geometry guess.
pub(crate) fn validated_paged_compact_extended_identity(
    context:&CheckpointContext<'_>,economy:&ForestEconomy,profiles:&ExtendedProfiles,mode:PagedExtendedMode,
)->Result<ExtendedProfileIdentity,String>{
    if !profiles.paged_ground||context.profile.selected_size().is_none(){return Err("paged ground requires actual explicitly selected E289 geometry/role".into());}
    let role=CompactExtendedRole::expected_profiles(mode.expectation(None,0),profiles)?;
    if role!=mode.role(){return Err("paged ground requires exact selected Solo/V19/LocalSplit role".into());}
    let prior=if mode==PagedExtendedMode::Solo{validated_compact_extended_identity(context,economy,profiles)?}
        else{validated_compact_extended_network_identity(context,economy,profiles)?};
    prior.with_paged_ground()
}

pub(crate) struct CompactExtendedCheckpointRead<'a>{
    core:CompactCheckpointRead<'a>,
    sections:ExtendedSections,
    world:WorldIdentity,
    source:u64,
    role:CompactExtendedRole,
    paged:Option<PagedExtendedMode>,
    paged_objects:Option<&'a GlobalObjectMarks>,
}
impl CompactExtendedCheckpointRead<'_>{
    pub(crate) fn world(&self)->WorldIdentity{self.world}
    pub(crate) fn source_sequence(&self)->u64{self.source}
    pub(crate) fn paged_mode(&self)->Option<PagedExtendedMode>{self.paged}
}
struct CompactExtendedCheckpoint{
    core:CompactGlobalCheckpoint,
    sections:ExtendedSections,
    role:CompactExtendedRole,
    paged:Option<PagedExtendedMode>,
}
/// Sole detached successful result: readiness and installation are the later
/// actual ExtendedSessionOwner/bridge step. No old leaf replica result.
pub(crate) struct CompactExtendedLoaded{
    pub(crate) core:LoadedCompactGlobalCheckpoint,
    pub(crate) ledger:SharedExternalLedger,
    pub(crate) industry:Option<IndustryState>,
    pub(crate) research:Option<GlobalResearch>,
    pub(crate) garage:Option<ValidatedGarageLedger>,
    pub(crate) stats:Option<GlobalProgressStats>,
    pub(crate) time:Option<crate::global_world_time::GlobalWorldTime>,
    pub(crate) jetpack:Option<JetpackReserveRecord>,
}

/// Actual one live authority and whole-frame retained domain witness.
/// Borrow the real compact mask instead of constructing a second mask.
/// Restore arithmetic is previewed only in a detached wallet with the exact
/// opaque canonical paid proof; no purchase/history replay occurs.
pub(crate) fn capture_compact_extended_checkpoint<'a>(
    context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,owner:&impl ExtendedCaptureAuthority,
    frost:&'a FrostSurface,economy:&ForestEconomy,story:&GlobalStoryAdapter,
    objects:&GlobalObjectMarks,parts:ExtendedCapture<'_>,witness:&impl ExtendedSceneWitness,
)->Result<CompactExtendedCheckpointRead<'a>,String>{
    capture_selected(context,profiles,owner,frost,economy,story,None,objects,parts,witness,None,None)
}
/// Separate Host entry only from the actual borrowed authoritative compact
/// replica. The existing typed capture witness must agree with its current
/// world/source and one wallet before any external spending or publication.
pub(crate) fn capture_compact_extended_host_checkpoint<'a>(
    context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,owner:&impl ExtendedCaptureAuthority,
    frost:&'a FrostSurface,economy:&ForestEconomy,story:&GlobalStoryAdapter,
    host:&FrostHost,objects:&GlobalObjectMarks,parts:ExtendedCapture<'_>,witness:&impl ExtendedSceneWitness,
)->Result<CompactExtendedCheckpointRead<'a>,String>{
    capture_selected(context,profiles,owner,frost,economy,story,Some(host),objects,parts,witness,None,None)
}
/// Explicit paged Solo capture. Same actual ledger and current original
/// scene witness, no dummy wallet or copied canonical frost.
pub(crate) fn capture_paged_compact_extended_checkpoint<'a>(
    context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,owner:&impl ExtendedCaptureAuthority,
    frost:&'a FrostSurface,economy:&ForestEconomy,story:&GlobalStoryAdapter,
    objects:&'a GlobalObjectMarks,parts:ExtendedCapture<'_>,witness:&impl ExtendedSceneWitness,mode:PagedExtendedMode,
)->Result<CompactExtendedCheckpointRead<'a>,String>{
    if mode!=PagedExtendedMode::Solo{return Err("paged Solo capture requires explicit Solo mode".into());}
    capture_selected(context,profiles,owner,frost,economy,story,None,objects,parts,witness,Some(mode),Some(objects))
}
pub(crate) fn capture_paged_compact_extended_host_checkpoint<'a>(
    context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,owner:&impl ExtendedCaptureAuthority,
    frost:&'a FrostSurface,economy:&ForestEconomy,story:&GlobalStoryAdapter,
    host:&FrostHost,objects:&'a GlobalObjectMarks,parts:ExtendedCapture<'_>,witness:&impl ExtendedSceneWitness,mode:PagedExtendedMode,
)->Result<CompactExtendedCheckpointRead<'a>,String>{
    if mode==PagedExtendedMode::Solo{return Err("paged Host capture requires explicit Host or LocalSplit mode".into());}
    capture_selected(context,profiles,owner,frost,economy,story,Some(host),objects,parts,witness,Some(mode),Some(objects))
}
fn capture_selected<'a>(
    context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,owner:&impl ExtendedCaptureAuthority,
    frost:&'a FrostSurface,economy:&ForestEconomy,story:&GlobalStoryAdapter,host:Option<&FrostHost>,
    objects:&GlobalObjectMarks,parts:ExtendedCapture<'_>,witness:&impl ExtendedSceneWitness,paged:Option<PagedExtendedMode>,
    paged_objects:Option<&'a GlobalObjectMarks>,
)->Result<CompactExtendedCheckpointRead<'a>,String>{
    if paged.is_some()!=profiles.paged_ground||paged.is_some()!=paged_objects.is_some()
        ||paged_objects.is_some_and(|m|!std::ptr::eq(m,objects)||!m.is_paged())||objects.is_paged()!=paged.is_some()
        ||!frost.is_compact()||economy.compact_paid_area_bits().is_none(){
        return Err("compact extended capture requires same actual compact Frost and paid wallet".into());
    }
    let role=if host.is_some(){CompactExtendedRole::host_profiles(profiles)?}else{
        if profiles.network_industry_topology_v15||profiles.network_hd_scene.is_some(){return Err("selected V15 topology or HD network cannot capture Solo storage".into());}
        CompactExtendedRole::Solo
    };
    let identity=if let Some(mode)=paged{
        if role!=mode.role(){return Err("foreign paged live capture role".into());}
        validated_paged_compact_extended_identity(context,economy,profiles,mode)?
    }else{match role{
        CompactExtendedRole::Solo=>validated_compact_extended_identity(context,economy,profiles)?,
        CompactExtendedRole::Host|CompactExtendedRole::HostV15|CompactExtendedRole::HostHdV16|CompactExtendedRole::HostHdCombinedV17|CompactExtendedRole::HostHdCombinedGeneratorV19|CompactExtendedRole::HostHdCombinedLocalSplit=>validated_compact_extended_network_identity(context,economy,profiles)?,
    }};
    let world=parts.ledger.world;
    if world.epoch==0||world.profile!=identity.fingerprint(){
        return Err("compact extended actual live world/profile mismatch".into());
    }
    let source=story.last_source_sequence();
    let network_world=if let Some(h)=host{
        let meta=h.compact_metadata().map_err(|e|format!("compact extended Host live metadata: {e:?}"))?;
        if !std::ptr::eq(h.surface(),frost)||meta.world!=world||meta.sequence!=source
            ||economy.compact_paid_area_bits()!=Some(meta.area.bits()){
            return Err("compact extended same actual Host/wallet/source witness mismatch".into());
        }
        Some(meta.world)
    }else{None};
    let (sections,proof)=capture_extended_sections(context,profiles,owner,frost,economy,story,
        network_world,&identity,parts,witness)?;
    // Selected paged original objects remain borrows of actual live marked
    // storage. Never collect the entire fragmented mark map into a Vec.
    let marks=if paged.is_some(){None}else{
        let marks=objects.snapshot();
        if marks.entries.is_empty()&&marks.revision==0{None}else{Some(marks)}
    };
    let core=if let Some(h)=host{
        global_checkpoint::capture_compact_extended_host_core(context,frost,economy,story,h,marks,
            profiles.configured_heat,identity.fingerprint())?
    }else{
        global_checkpoint::capture_compact_extended_core(context,frost,economy,story,marks,
            profiles.configured_heat,identity.fingerprint())?
    };
    let (wallet,bits)=if host.is_some(){
        let (w,b,actual)=core.extended_host_wallet()?;
        if Some(actual)!=network_world{return Err("foreign compact extended captured Host metadata".into());}
        (w,b)
    }else{core.extended_wallet()?};
    let owned:Vec<_>=(0..economy.tools().len()).filter(|&i|economy.is_owned(i)).collect();
    let checked=restore_typed_wallet(economy,&owned,economy.selected_index(),wallet,Some(bits),&proof)?;
    validate_wallet_recapture(&checked,wallet,bits,profiles.configured_heat)?;
    Ok(CompactExtendedCheckpointRead{core,sections,world,source,role,paged,paged_objects})
}
fn validate_wallet_recapture(
    economy:&ForestEconomy,wallet:&crate::save::ForestWallet,bits:(u64,u64),configured:bool,
)->Result<(),String>{
    let (actual,_)=global_save_adapter::capture_wallet_metadata(economy,configured)?;
    if &actual!=wallet||economy.compact_paid_area_bits()!=Some(bits)
        ||actual.starting_balance.to_bits()!=wallet.starting_balance.to_bits()
        ||actual.money_per_m2.to_bits()!=wallet.money_per_m2.to_bits()
        ||actual.spent.to_bits()!=wallet.spent.to_bits()
        ||actual.balance.to_bits()!=wallet.balance.to_bits()
        ||actual.paid_area_m2.to_bits()!=wallet.paid_area_m2.to_bits(){
        return Err("compact extended reconstructed full wallet/paid frontier differs from actual capture".into());
    }
    Ok(())
}

fn encode_checkpoint(read:&CompactExtendedCheckpointRead<'_>,limits:CompactFrostLimits,max_bytes:usize)
    ->Result<Vec<u8>,String>{
    if read.paged.is_some(){return Err("paged checkpoint cannot use old bounded encoder".into());}
    let limit=max_bytes.min(MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES);
    let remaining=limit.checked_sub(FRAME_HEADER+SECTION_HEADER).ok_or("compact extended outer frame bound")?;
    let core=match read.role{
        CompactExtendedRole::Solo=>global_checkpoint::encode_compact_extended_core(&read.core,limits,remaining)?,
        CompactExtendedRole::Host|CompactExtendedRole::HostV15|CompactExtendedRole::HostHdV16|CompactExtendedRole::HostHdCombinedV17|CompactExtendedRole::HostHdCombinedGeneratorV19|CompactExtendedRole::HostHdCombinedLocalSplit=>global_checkpoint::encode_compact_extended_host_core(&read.core,limits,remaining)?,
    };
    let bytes=encode_extended_frame(&core,read.sections.read(),read.role.magic(),MAX_COMPACT_CHECKPOINT_BYTES)?;
    if bytes.len()>limit{return Err("compact extended outer frame exceeds byte bound".into());}
    Ok(bytes)
}
fn parse_checkpoint(
    bytes:&[u8],context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,
    expectation:CheckpointExpectation,limits:CompactFrostLimits,max_bytes:usize,
)->Result<CompactExtendedCheckpoint,String>{
    if profiles.paged_ground{return Err("paged profile cannot use bounded historical compact reader".into());}
    let role=CompactExtendedRole::expected_profiles(expectation,profiles)?;
    let limit=max_bytes.min(MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES);
    let frame=parse_extended_frame(bytes,role.magic(),MAX_COMPACT_CHECKPOINT_BYTES,limit)?;
    // Select frozen profile independently of the untrusted file. The actual
    // decoded empty catalogue is checked again, so changing balancing while
    // reading cannot turn the old paid metadata into new terms.
    let config=ForestEconomy::load_for_extended(context.asset_root,profiles.configured_heat)?;
    let identity=match role{
        CompactExtendedRole::Solo=>validated_compact_extended_identity(context,&config,profiles)?,
        CompactExtendedRole::Host|CompactExtendedRole::HostV15|CompactExtendedRole::HostHdV16|CompactExtendedRole::HostHdCombinedV17|CompactExtendedRole::HostHdCombinedGeneratorV19|CompactExtendedRole::HostHdCombinedLocalSplit=>validated_compact_extended_network_identity(context,&config,profiles)?,
    };
    drop(config);
    let core=match role{
        CompactExtendedRole::Solo=>global_checkpoint::decode_compact_extended_core(frame.core(),context,profiles.configured_heat,
            expectation,limits,MAX_COMPACT_CHECKPOINT_BYTES,identity.fingerprint())?,
        CompactExtendedRole::Host|CompactExtendedRole::HostV15|CompactExtendedRole::HostHdV16|CompactExtendedRole::HostHdCombinedV17|CompactExtendedRole::HostHdCombinedGeneratorV19|CompactExtendedRole::HostHdCombinedLocalSplit=>global_checkpoint::decode_compact_extended_host_core(frame.core(),context,profiles.configured_heat,
            expectation,limits,MAX_COMPACT_CHECKPOINT_BYTES,identity.fingerprint())?,
    };
    let sections=frame.decode_sections()?;
    Ok(CompactExtendedCheckpoint{core,sections,role,paged:None})
}
fn world_and_source(cp:&CompactExtendedCheckpoint)->Result<(WorldIdentity,u64),String>{
    let (source,profile,network)=match cp.role{
        CompactExtendedRole::Solo=>{let(_,_,_,s,p)=cp.core.extended_core_parts()?;(s,p,None)},
        CompactExtendedRole::Host|CompactExtendedRole::HostV15|CompactExtendedRole::HostHdV16|CompactExtendedRole::HostHdCombinedV17|CompactExtendedRole::HostHdCombinedGeneratorV19|CompactExtendedRole::HostHdCombinedLocalSplit=>{let(_,_,_,s,p,w)=cp.core.extended_host_core_parts()?;(s,p,Some(w))},
    };
    let world=cp.sections.ledger.world;
    if world.epoch==0||world.profile!=profile||network.is_some_and(|w|w!=world){
        return Err("compact extended envelope/core world mismatch".into());
    }
    Ok((world,source))
}
struct CheckedRestore{
    economy:ForestEconomy,
    domains:RestoredExtendedSections,
}
/// Validate the actual detached physical core and the same original typed
/// domain rows before restoring the complete spend exactly once. Never
/// call the standalone tool-only decoder or synthesize a legacy FrostSave.
fn validate_payload(
    cp:&CompactExtendedCheckpoint,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,
    expected_world:WorldIdentity,expectation:CheckpointExpectation,witness:&impl ExtendedSceneWitness,
)->Result<CheckedRestore,String>{
    if cp.paged.is_some()!=profiles.paged_ground||cp.role!=CompactExtendedRole::expected_profiles(expectation,profiles)?{return Err("foreign compact extended role expectation".into());}
    let (prepared,wallet,bits,frontier,profile,network_world)=match cp.role{
        CompactExtendedRole::Solo=>{let(a,b,c,d,e)=cp.core.extended_core_parts()?;(a,b,c,d,e,None)},
        CompactExtendedRole::Host|CompactExtendedRole::HostV15|CompactExtendedRole::HostHdV16|CompactExtendedRole::HostHdCombinedV17|CompactExtendedRole::HostHdCombinedGeneratorV19|CompactExtendedRole::HostHdCombinedLocalSplit=>{let(a,b,c,d,e,w)=cp.core.extended_host_core_parts()?;(a,b,c,d,e,Some(w))},
    };
    let (world,source)=world_and_source(cp)?;
    let identity=if let Some(mode)=cp.paged{
        if cp.role!=mode.role(){return Err("foreign paged detached role".into());}
        validated_paged_compact_extended_identity(context,&prepared.economy,profiles,mode)?
    }else{match cp.role{
        CompactExtendedRole::Solo=>validated_compact_extended_identity(context,&prepared.economy,profiles)?,
        CompactExtendedRole::Host|CompactExtendedRole::HostV15|CompactExtendedRole::HostHdV16|CompactExtendedRole::HostHdCombinedV17|CompactExtendedRole::HostHdCombinedGeneratorV19|CompactExtendedRole::HostHdCombinedLocalSplit=>validated_compact_extended_network_identity(context,&prepared.economy,profiles)?,
    }};
    let selected=match cp.role{
        CompactExtendedRole::Solo=>identity.compact_solo_storage()&&!identity.compact_network_storage()&&!identity.industry_topology_v15()&&identity.hd_network_scene_selection().is_none(),
        CompactExtendedRole::Host=>identity.compact_network_storage()&&!identity.compact_solo_storage()&&!identity.industry_topology_v15()&&identity.hd_network_scene_selection().is_none(),
        CompactExtendedRole::HostV15=>identity.compact_network_storage()&&!identity.compact_solo_storage()&&identity.industry_topology_v15()&&identity.hd_network_scene_selection().is_none(),
        CompactExtendedRole::HostHdV16=>identity.compact_network_storage()&&!identity.compact_solo_storage()&&!identity.industry_topology_v15()
            &&identity.hd_network_scene_selection().is_some_and(|selection|
                profiles.network_hd_scene.as_ref().is_some_and(|hd|selection==(hd.homebase_selection(),hd.tree_profile_tag()))),
        CompactExtendedRole::HostHdCombinedV17=>identity.compact_network_storage()&&!identity.compact_solo_storage()&&identity.industry_topology_v15()
            &&identity.hd_combined_network_terms().is_some()&&identity.hd_combined_generator_network_terms().is_none()
            &&profiles.hd_combined_network_selected()&&!profiles.hd_combined_generator_network_selected()
            &&identity.hd_network_scene_selection().is_some_and(|selection|
                profiles.network_hd_scene.as_ref().is_some_and(|hd|selection==(hd.homebase_selection(),hd.tree_profile_tag()))),
        CompactExtendedRole::HostHdCombinedGeneratorV19|CompactExtendedRole::HostHdCombinedLocalSplit=>{
            let generator=profiles.generator_terms().map(FrozenGasGeneratorTerms::frozen_identity_bytes).transpose()?;
            identity.compact_network_storage()&&!identity.compact_solo_storage()&&identity.industry_topology_v15()
                &&identity.hd_combined_network_terms().is_some()&&profiles.hd_combined_generator_network_selected()
                &&generator.is_some()&&identity.hd_combined_generator_network_terms()==generator.as_deref()
                &&identity.local_split_selected()==(cp.role==CompactExtendedRole::HostHdCombinedLocalSplit)
                &&profiles.local_split==identity.local_split_selected()
                &&identity.hd_network_scene_selection().is_some_and(|selection|
                    profiles.network_hd_scene.as_ref().is_some_and(|hd|selection==(hd.homebase_selection(),hd.tree_profile_tag())))
        },
    };
    if world!=expected_world||source!=frontier||profile!=identity.fingerprint()||!selected||identity.paged_ground_selected()!=cp.paged.is_some(){
        return Err("foreign actual compact extended immutable profile/frontier".into());
    }
    let sections=cp.sections.read();
    let mode=validate_extended_sections_binding(context,profiles,sections,expected_world,expectation,
        frontier,network_world)?;
    let domains=restore_extended_domains(context,profiles,sections,expected_world,profile,frontier,mode,
        prepared,witness)?;
    let mut economy=restore_typed_wallet(&prepared.economy,&prepared.owned,prepared.selected,wallet,
        Some(bits),&domains.proof)?;
    validate_wallet_recapture(&economy,wallet,bits,profiles.configured_heat)?;
    let domains=finish_extended_domains(context,sections,expected_world,frontier,mode,&prepared.frost,
        &mut economy,domains,witness)?;
    Ok(CheckedRestore{economy,domains})
}
fn finish(cp:CompactExtendedCheckpoint,checked:CheckedRestore)->Result<CompactExtendedLoaded,String>{
    let CheckedRestore{economy,domains}=checked;
    let core=match cp.role{
        CompactExtendedRole::Solo=>global_checkpoint::finish_compact_extended_core(cp.core,economy)?,
        CompactExtendedRole::Host|CompactExtendedRole::HostV15|CompactExtendedRole::HostHdV16|CompactExtendedRole::HostHdCombinedV17|CompactExtendedRole::HostHdCombinedGeneratorV19|CompactExtendedRole::HostHdCombinedLocalSplit=>global_checkpoint::finish_compact_extended_host_core(cp.core,economy)?,
    };
    let RestoredExtendedSections{ledger,industry,research,garage,stats,time,jetpack}=domains;
    Ok(CompactExtendedLoaded{core,ledger,industry,research,garage,stats,time,jetpack})
}
fn read_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,expectation:CheckpointExpectation,
    limits:CompactFrostLimits,max_bytes:usize,
)->Result<CompactExtendedCheckpoint,String>{
    if profiles.paged_ground{return Err("paged profile cannot open old compact file/slot".into());}
    let limit=max_bytes.min(MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES);
    let bytes=global_checkpoint::read_checkpoint_bytes_for_extension(path,limit,CompactExtendedRole::expected_profiles(expectation,profiles)?.extension())?;
    parse_checkpoint(&bytes,context,profiles,expectation,limits,limit)
}

pub(crate) fn load_compact_extended_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,expected_world:WorldIdentity,
    minimum_source:u64,limits:CompactFrostLimits,max_bytes:usize,witness:&impl ExtendedSceneWitness,
)->Result<CompactExtendedLoaded,String>{
    let expectation=CheckpointExpectation{minimum_source_sequence:minimum_source,..CheckpointExpectation::solo()};
    let cp=read_checkpoint(path,context,profiles,expectation,limits,max_bytes)?;
    let checked=validate_payload(&cp,context,profiles,expected_world,expectation,witness)?;
    finish(cp,checked)
}
/// Cold explicit selected slot, same actual independent frozen profile as
/// the historical selected restore. Only the authenticated/validated stored
/// epoch is obtained from the one selected slot; no guessed world or fallback.
pub(crate) fn load_selected_compact_extended_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,minimum_source:u64,
    limits:CompactFrostLimits,max_bytes:usize,witness:&impl ExtendedSceneWitness,
)->Result<(WorldIdentity,CompactExtendedLoaded),String>{
    let expectation=CheckpointExpectation{minimum_source_sequence:minimum_source,..CheckpointExpectation::solo()};
    let cp=read_checkpoint(path,context,profiles,expectation,limits,max_bytes)?;
    let (world,_)=world_and_source(&cp)?;
    let checked=validate_payload(&cp,context,profiles,world,expectation,witness)?;
    Ok((world,finish(cp,checked)?))
}
pub(crate) fn load_compact_extended_checkpoint_successor(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,prior:&CompactExtendedCheckpointRead<'_>,
    minimum_source:u64,limits:CompactFrostLimits,max_bytes:usize,witness:&impl ExtendedSceneWitness,
)->Result<CompactExtendedLoaded,String>{
    if prior.role!=CompactExtendedRole::Solo||prior.paged.is_some(){return Err("historical compact Extended Solo successor requires old Solo capture".into());}
    let expectation=CheckpointExpectation{minimum_source_sequence:minimum_source.max(prior.source),..CheckpointExpectation::solo()};
    let next=read_checkpoint(path,context,profiles,expectation,limits,max_bytes)?;
    let checked=validate_payload(&next,context,profiles,prior.world,expectation,witness)?;
    global_checkpoint::validate_compact_extended_read_successor(&prior.core,&next.core)?;
    validate_extended_sections_successor(prior.sections.read(),next.sections.read())?;
    finish(next,checked)
}

/// Cold Host restore of the separately selected private Host slot. Exact
/// stored world metadata and full typed domain/ledger proof retained;
/// existing expected-world and trusted source frontier cannot regress.
pub(crate) fn load_selected_compact_extended_host_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,
    expected_world:Option<WorldIdentity>,minimum_source:u64,limits:CompactFrostLimits,max_bytes:usize,
    witness:&impl ExtendedSceneWitness,
)->Result<(WorldIdentity,CompactExtendedLoaded),String>{
    let expectation=CheckpointExpectation::host(expected_world,minimum_source);
    let cp=read_checkpoint(path,context,profiles,expectation,limits,max_bytes)?;
    let (world,_)=world_and_source(&cp)?;
    let checked=validate_payload(&cp,context,profiles,world,expectation,witness)?;
    Ok((world,finish(cp,checked)?))
}
pub(crate) fn load_compact_extended_host_checkpoint_successor(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,prior:&CompactExtendedCheckpointRead<'_>,
    minimum_source:u64,limits:CompactFrostLimits,max_bytes:usize,witness:&impl ExtendedSceneWitness,
)->Result<CompactExtendedLoaded,String>{
    if prior.role!=CompactExtendedRole::host_profiles(profiles)?||prior.paged.is_some(){return Err("compact Extended Host successor requires same explicit old topology role".into());}
    let expectation=CheckpointExpectation::host(Some(prior.world),minimum_source.max(prior.source));
    let next=read_checkpoint(path,context,profiles,expectation,limits,max_bytes)?;
    let checked=validate_payload(&next,context,profiles,prior.world,expectation,witness)?;
    global_checkpoint::validate_compact_extended_read_successor(&prior.core,&next.core)?;
    validate_extended_sections_successor(prior.sections.read(),next.sections.read())?;
    finish(next,checked)
}

fn same_sections(a:ExtendedSectionsRead<'_>,b:ExtendedSectionsRead<'_>)->Result<bool,String>{
    // Exact canonical typed metadata roundtrip, bounded domain payloads
    // only; don't clone/re-encode the whole physical Frost to compare.
    Ok(a.industry==b.industry&&a.research==b.research&&a.stats==b.stats&&a.station==b.station&&a.jetpack==b.jetpack
        &&encode_required(a.ledger)?==encode_required(b.ledger)?
        &&encode_optional(a.garage)?==encode_optional(b.garage)?
        &&encode_optional(a.time.as_ref())?==encode_optional(b.time.as_ref())?
        &&encode_optional(a.storage_power)?==encode_optional(b.storage_power)?)
}
pub(crate) fn write_compact_extended_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,read:&CompactExtendedCheckpointRead<'_>,
    limits:CompactFrostLimits,max_bytes:usize,witness:&impl ExtendedSceneWitness,
)->Result<(),String>{
    if read.role!=CompactExtendedRole::Solo{return Err("historical compact Extended Solo writer requires Solo capture".into());}
    write_checkpoint(path,context,profiles,read,limits,max_bytes,witness,true)
}
pub(crate) fn write_compact_extended_checkpoint_new(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,read:&CompactExtendedCheckpointRead<'_>,
    limits:CompactFrostLimits,max_bytes:usize,witness:&impl ExtendedSceneWitness,
)->Result<(),String>{
    if read.role!=CompactExtendedRole::Solo{return Err("historical compact Extended Solo writer requires Solo capture".into());}
    write_checkpoint(path,context,profiles,read,limits,max_bytes,witness,false)
}
pub(crate) fn write_compact_extended_host_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,read:&CompactExtendedCheckpointRead<'_>,
    limits:CompactFrostLimits,max_bytes:usize,witness:&impl ExtendedSceneWitness,
)->Result<(),String>{
    if read.role!=CompactExtendedRole::host_profiles(profiles)?{return Err("compact Extended Host writer requires same explicit topology role".into());}
    write_checkpoint(path,context,profiles,read,limits,max_bytes,witness,true)
}
pub(crate) fn write_compact_extended_host_checkpoint_new(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,read:&CompactExtendedCheckpointRead<'_>,
    limits:CompactFrostLimits,max_bytes:usize,witness:&impl ExtendedSceneWitness,
)->Result<(),String>{
    if read.role!=CompactExtendedRole::host_profiles(profiles)?{return Err("compact Extended Host writer requires same explicit topology role".into());}
    write_checkpoint(path,context,profiles,read,limits,max_bytes,witness,false)
}
fn write_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,read:&CompactExtendedCheckpointRead<'_>,
    limits:CompactFrostLimits,max_bytes:usize,witness:&impl ExtendedSceneWitness,allow_existing:bool,
)->Result<(),String>{
    if profiles.paged_ground||read.paged.is_some(){return Err("paged profile cannot publish old compact file/slot".into());}
    global_checkpoint::explicit_path_for_extension(path,read.role.extension())?;
    let limit=max_bytes.min(MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES);
    let bytes=encode_checkpoint(read,limits,limit)?;
    let expectation=read.role.expectation(read.world,read.source);
    let candidate=parse_checkpoint(&bytes,context,profiles,expectation,limits,limit)?;
    if world_and_source(&candidate)?!=(read.world,read.source)
        ||!same_sections(read.sections.read(),candidate.sections.read())?{
        return Err("compact extended encoded domain candidate differs from actual capture".into());
    }
    global_checkpoint::validate_compact_extended_encoded_capture(&read.core,&candidate.core)?;
    drop(validate_payload(&candidate,context,profiles,read.world,expectation,witness)?);
    // Same exact existing atomic publication primitive. Validate the actual
    // old detached source (including prior paid station stage) and both
    // physical and typed ledger/domain monotonicity before replacement.
    global_checkpoint::publish_validated_checkpoint_bytes_for_extension(path,&bytes,limit,allow_existing,
        read.role.extension(),|old_bytes|{
            let old_expectation=read.role.expectation(read.world,0);
            let old=parse_checkpoint(old_bytes,context,profiles,old_expectation,limits,limit)?;
            drop(validate_payload(&old,context,profiles,read.world,old_expectation,witness)?);
            global_checkpoint::validate_compact_extended_core_successor(&old.core,&candidate.core)?;
            validate_extended_sections_successor(old.sections.read(),candidate.sections.read())
        })
}

const MAX_PAGED_META_FRAME_BYTES:usize=MAX_EXTENDED_BYTES-MAX_FILE_BYTES+global_checkpoint::MAX_PAGED_CORE_METADATA_BYTES;
fn paged_metadata(read:&CompactExtendedCheckpointRead<'_>,mode:PagedExtendedMode)->Result<Vec<u8>,String>{
    if read.paged!=Some(mode)||read.role!=mode.role(){return Err("foreign actual paged metadata capture".into());}
    let core=global_checkpoint::encode_paged_extended_core_metadata(&read.core,read.world)?;
    let bytes=encode_extended_frame(&core,read.sections.read(),mode.magic(),global_checkpoint::MAX_PAGED_CORE_METADATA_BYTES)?;
    if bytes.len()>MAX_PAGED_META_FRAME_BYTES{return Err("paged typed metadata bounds".into());}
    Ok(bytes)
}
fn read_paged_checkpoint(
    r:&mut dyn std::io::Read,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,mode:PagedExtendedMode,
    expected_world:Option<WorldIdentity>,minimum_source:u64,
)->Result<CompactExtendedCheckpoint,String>{
    let expectation=mode.expectation(expected_world,minimum_source);
    let role=CompactExtendedRole::expected_profiles(expectation,profiles)?;
    if role!=mode.role(){return Err("foreign actual paged role".into());}
    let config=ForestEconomy::load_for_extended(context.asset_root,profiles.configured_heat)?;
    let identity=validated_paged_compact_extended_identity(context,&config,profiles,mode)?;
    drop(config);
    let mut header=[0u8;FRAME_HEADER];r.read_exact(&mut header).map_err(|e|format!("paged metadata header: {e}"))?;
    if header[..8]!=mode.magic(){return Err("not an explicit selected paged checkpoint".into());}
    let payload=usize::try_from(u64_at(&header,10)).map_err(|_|"paged metadata size")?;
    let size=FRAME_HEADER.checked_add(payload).filter(|n|*n<=MAX_PAGED_META_FRAME_BYTES)
        .ok_or("paged typed metadata bound")?;
    if payload<SECTION_HEADER{return Err("truncated paged metadata header".into());}
    let mut bytes=Vec::with_capacity(size);bytes.extend(header);bytes.resize(size,0);
    r.read_exact(&mut bytes[FRAME_HEADER..]).map_err(|e|format!("paged metadata: {e}"))?;
    let frame=parse_extended_frame(&bytes,mode.magic(),global_checkpoint::MAX_PAGED_CORE_METADATA_BYTES,MAX_PAGED_META_FRAME_BYTES)?;
    // Metadata section only (not the whole scalar state). Existing exact
    // typed decoder remains authoritative; inspect its actual epoch/profile
    // before allocating detached ground pages.
    let core_meta=frame.core().to_vec();
    let sections=frame.decode_sections()?;
    let world=sections.ledger.world;
    if world.epoch==0||world.profile!=identity.fingerprint()||expected_world.is_some_and(|w|w!=world){
        return Err("foreign actual paged metadata selected profile/epoch".into());
    }
    drop(bytes);
    let mut core=global_checkpoint::decode_paged_extended_core(&core_meta,r,context,profiles.configured_heat,expectation,world)?;
    let source=if mode==PagedExtendedMode::Solo{core.extended_core_parts()?.3}else{core.extended_host_core_parts()?.3};
    let terrain=context.profile.recreate_terrain()?;
    let objects=read_paged_objects(&mut *r,ObjectDiskBinding{world_epoch:world.epoch,world_profile:world.profile,source_sequence:source},context.layout,&terrain)?;
    global_checkpoint::attach_paged_extended_objects(&mut core,objects)?;
    if r.read(&mut[0;1]).map_err(|e|e.to_string())?!=0{return Err("trailing bytes after complete paged checkpoint".into());}
    Ok(CompactExtendedCheckpoint{core,sections,role,paged:Some(mode)})
}
/// Cold selected paged restart. Never load these bytes with the old
/// compact envelope or infer a new role from the stored file.
pub(crate) fn load_selected_paged_compact_extended_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,mode:PagedExtendedMode,
    expected_world:Option<WorldIdentity>,minimum_source:u64,witness:&impl ExtendedSceneWitness,
)->Result<(WorldIdentity,CompactExtendedLoaded),String>{
    let mut reader=global_checkpoint::open_checkpoint_stream_for_extension(path,mode.extension())?;
    let cp=read_paged_checkpoint(&mut reader,context,profiles,mode,expected_world,minimum_source)?;
    let(world,_)=world_and_source(&cp)?;
    let checked=validate_payload(&cp,context,profiles,world,mode.expectation(Some(world),minimum_source),witness)?;
    Ok((world,finish(cp,checked)?))
}
pub(crate) fn load_paged_compact_extended_checkpoint_successor(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,prior:&CompactExtendedCheckpointRead<'_>,
    mode:PagedExtendedMode,minimum_source:u64,witness:&impl ExtendedSceneWitness,
)->Result<CompactExtendedLoaded,String>{
    if prior.paged!=Some(mode)||prior.role!=mode.role(){return Err("foreign paged current successor".into());}
    let minimum=minimum_source.max(prior.source);let expectation=mode.expectation(Some(prior.world),minimum);
    let mut reader=global_checkpoint::open_checkpoint_stream_for_extension(path,mode.extension())?;
    let next=read_paged_checkpoint(&mut reader,context,profiles,mode,Some(prior.world),minimum)?;
    let checked=validate_payload(&next,context,profiles,prior.world,expectation,witness)?;
    global_checkpoint::validate_paged_extended_read_successor(&prior.core,&next.core)?;
    validate_paged_object_successor(prior.paged_objects.ok_or("actual prior paged object marks missing")?,global_checkpoint::paged_extended_objects(&next.core)?)?;
    validate_extended_sections_successor(prior.sections.read(),next.sections.read())?;
    finish(next,checked)
}
/// Actual immutable paid fingerprint/capture, private unique temp + sync,
/// complete exact ordered readback and independently validated old typed
/// monotonic file before atomic replacement. No total ground-size cap or
/// copied candidate scalar map. Old file may require its own detached
/// sparse restore for physical/region/domain validation; drop it before
/// streaming the candidate.
pub(crate) fn write_paged_compact_extended_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,read:&CompactExtendedCheckpointRead<'_>,
    mode:PagedExtendedMode,witness:&impl ExtendedSceneWitness,allow_existing:bool,
)->Result<(),String>{
    if !profiles.paged_ground||read.paged!=Some(mode)||read.role!=mode.role(){return Err("foreign actual paged write role".into());}
    let metadata=paged_metadata(read,mode)?;
    let marks=read.paged_objects.ok_or("actual paged object capture missing")?;
    let binding=ObjectDiskBinding{world_epoch:read.world.epoch,world_profile:read.world.profile,source_sequence:read.source};
    let terrain=context.profile.recreate_terrain()?;
    global_checkpoint::publish_validated_checkpoint_stream_for_extension(path,allow_existing,mode.extension(),|old|{
        let old_cp=read_paged_checkpoint(old,context,profiles,mode,Some(read.world),0)?;
        drop(validate_payload(&old_cp,context,profiles,read.world,mode.expectation(Some(read.world),0),witness)?);
        global_checkpoint::validate_compact_extended_previous_to_read(&old_cp.core,&read.core)?;
        validate_paged_object_successor(global_checkpoint::paged_extended_objects(&old_cp.core)?,marks)?;
        validate_extended_sections_successor(old_cp.sections.read(),read.sections.read())
    },|out|{
        out.write_all(&metadata).map_err(|e|e.to_string())?;
        global_checkpoint::write_paged_extended_ground(&read.core,read.world,&mut *out)?;
        write_paged_objects(&mut *out,binding,marks)
    },|input|{
        // Exact comparison of the bounded typed manifest and then every
        // actual canonical ground row, without building another scalar map.
        let mut at=0;let mut scratch=[0u8;32*1024];
        while at<metadata.len(){
            let n=(metadata.len()-at).min(scratch.len());
            input.read_exact(&mut scratch[..n]).map_err(|e|e.to_string())?;
            if scratch[..n]!=metadata[at..at+n]{return Err("paged typed metadata readback differs".into());}
            at+=n;
        }
        global_checkpoint::verify_paged_extended_ground(&read.core,read.world,&mut *input)?;
        verify_paged_objects_against(&mut *input,binding,marks,context.layout,&terrain)
    })
}

#[cfg(test)]
mod role_tests{
    use super::*;
    #[test]
    fn paged_domain_never_aliases_an_old_slot_or_role(){
        let modes=[PagedExtendedMode::Solo,PagedExtendedMode::Host,PagedExtendedMode::LocalSplit];
        for(i,a)in modes.into_iter().enumerate(){
            assert_ne!(a.extension(),a.role().extension());assert_ne!(a.magic(),a.role().magic());
            for b in modes.into_iter().skip(i+1){assert_ne!(a.extension(),b.extension());assert_ne!(a.magic(),b.magic());}
        }
        let world=WorldIdentity{epoch:3,profile:7};
        assert!(matches!(PagedExtendedMode::Solo.expectation(Some(world),9).authority,AuthorityExpectation::Solo));
        assert!(matches!(PagedExtendedMode::Host.expectation(Some(world),9).authority,AuthorityExpectation::Host(Some(w))if w==world));
    }
    #[test]
    fn exact_compact_extended_host_role_never_uses_solo_magic_slot_or_expectation(){
        let world=WorldIdentity{epoch:3,profile:7};
        let solo=CompactExtendedRole::Solo;let host=CompactExtendedRole::Host;let v15=CompactExtendedRole::HostV15;let hd=CompactExtendedRole::HostHdV16;
        assert_ne!(solo.magic(),host.magic());assert_ne!(solo.extension(),host.extension());
        assert_ne!(v15.magic(),host.magic());assert_ne!(v15.extension(),host.extension());
        assert_eq!(v15.magic(),*b"FRGLBCTP");
        assert_eq!(solo.magic(),*b"FRGLBCEX");
        assert_eq!(host.magic(),*b"FRGLBCNH");
        assert_eq!(hd.magic(),*b"FRGLBCHD");
        for old in [solo,host,v15]{assert_ne!(hd.magic(),old.magic());assert_ne!(hd.extension(),old.extension());}
        let combined=CompactExtendedRole::HostHdCombinedV17;
        assert_eq!(combined.magic(),*b"FRGLBC17");
        for old in [solo,host,v15,hd]{assert_ne!(combined.magic(),old.magic());assert_ne!(combined.extension(),old.extension());}
        assert_eq!(combined.expectation(world,8).authority,AuthorityExpectation::Host(Some(world)));
        let generator=CompactExtendedRole::HostHdCombinedGeneratorV19;
        assert_eq!(generator.magic(),*b"FRGLBC19");
        for old in [solo,host,v15,hd,combined]{
            assert_ne!(generator.magic(),old.magic());assert_ne!(generator.extension(),old.extension());
        }
        assert_eq!(generator.expectation(world,8).authority,AuthorityExpectation::Host(Some(world)));
        let split=CompactExtendedRole::HostHdCombinedLocalSplit;
        assert_eq!(split.magic(),*b"FRGLBCSL");
        for old in [solo,host,v15,hd,combined,generator]{assert_ne!(split.magic(),old.magic());assert_ne!(split.extension(),old.extension());}
        assert_eq!(split.expectation(world,8).authority,AuthorityExpectation::Host(Some(world)));
        let s=solo.expectation(world,8);let h=host.expectation(world,8);
        assert_eq!(s.authority,AuthorityExpectation::Solo);
        assert_eq!(h.authority,AuthorityExpectation::Host(Some(world)));
        assert_eq!(s.minimum_source_sequence,h.minimum_source_sequence);
        assert_eq!(CompactExtendedRole::expected(s,false,false).unwrap(),solo);assert_eq!(CompactExtendedRole::expected(h,false,false).unwrap(),host);
        assert!(CompactExtendedRole::expected(s,true,false).is_err());assert_eq!(CompactExtendedRole::expected(h,true,false).unwrap(),v15);
        assert!(CompactExtendedRole::expected(s,false,true).is_err());assert_eq!(CompactExtendedRole::expected(h,false,true).unwrap(),hd);
        assert!(CompactExtendedRole::expected(h,true,true).is_err());
    }
}
