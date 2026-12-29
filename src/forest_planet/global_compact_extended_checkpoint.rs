//! Explicit compact Extended Solo checkpoint envelope. Reuse the one existing
//! typed external ledger/scene/time/research/garage validation and the one
//! physical compact Frost. No legacy empty mask or public raw-spend restore.
use super::*;
use crate::{
    global_checkpoint::{CompactCheckpointRead,CompactGlobalCheckpoint,LoadedCompactGlobalCheckpoint,
        MAX_COMPACT_CHECKPOINT_BYTES},
    thaw::CompactFrostLimits,
};

const MAGIC:[u8;8]=*b"FRGLBCEX";
pub(crate) const COMPACT_EXTENDED_CHECKPOINT_EXTENSION:&str="forest-globe-compact-extended-checkpoint";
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
    validated_extended_identity(context,economy,profiles)?.with_compact_solo_storage()
}

pub(crate) struct CompactExtendedCheckpointRead<'a>{
    core:CompactCheckpointRead<'a>,
    sections:ExtendedSections,
    world:WorldIdentity,
    source:u64,
}
impl CompactExtendedCheckpointRead<'_>{
    pub(crate) fn world(&self)->WorldIdentity{self.world}
    pub(crate) fn source_sequence(&self)->u64{self.source}
}
struct CompactExtendedCheckpoint{
    core:CompactGlobalCheckpoint,
    sections:ExtendedSections,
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
}

/// Actual one live Solo authority and whole-frame retained domain witness.
/// Borrow the real compact mask instead of constructing a second mask.
/// Restore arithmetic is previewed only in a detached wallet with the exact
/// opaque canonical paid proof; no purchase/history replay occurs.
pub(crate) fn capture_compact_extended_checkpoint<'a>(
    context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,owner:&impl ExtendedCaptureAuthority,
    frost:&'a FrostSurface,economy:&ForestEconomy,story:&GlobalStoryAdapter,
    objects:&GlobalObjectMarks,parts:ExtendedCapture<'_>,witness:&impl ExtendedSceneWitness,
)->Result<CompactExtendedCheckpointRead<'a>,String>{
    if !frost.is_compact()||economy.compact_paid_area_bits().is_none(){
        return Err("compact extended capture requires same actual compact Frost and paid wallet".into());
    }
    let identity=validated_compact_extended_identity(context,economy,profiles)?;
    let world=parts.ledger.world;
    if world.epoch==0||world.profile!=identity.fingerprint(){
        return Err("compact extended actual live world/profile mismatch".into());
    }
    let source=story.last_source_sequence();
    let (sections,proof)=capture_extended_sections(context,profiles,owner,frost,economy,story,
        None,&identity,parts,witness)?;
    let marks=objects.snapshot();
    let marks=if marks.entries.is_empty()&&marks.revision==0{None}else{Some(marks)};
    let core=global_checkpoint::capture_compact_extended_core(context,frost,economy,story,marks,
        profiles.configured_heat,identity.fingerprint())?;
    let (wallet,bits)=core.extended_wallet()?;
    let owned:Vec<_>=(0..economy.tools().len()).filter(|&i|economy.is_owned(i)).collect();
    let checked=restore_typed_wallet(economy,&owned,economy.selected_index(),wallet,Some(bits),&proof)?;
    validate_wallet_recapture(&checked,wallet,bits,profiles.configured_heat)?;
    Ok(CompactExtendedCheckpointRead{core,sections,world,source})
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
    let limit=max_bytes.min(MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES);
    let remaining=limit.checked_sub(FRAME_HEADER+SECTION_HEADER).ok_or("compact extended outer frame bound")?;
    let core=global_checkpoint::encode_compact_extended_core(&read.core,limits,remaining)?;
    let bytes=encode_extended_frame(&core,read.sections.read(),MAGIC,MAX_COMPACT_CHECKPOINT_BYTES)?;
    if bytes.len()>limit{return Err("compact extended outer frame exceeds byte bound".into());}
    Ok(bytes)
}
fn parse_checkpoint(
    bytes:&[u8],context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,
    expectation:CheckpointExpectation,limits:CompactFrostLimits,max_bytes:usize,
)->Result<CompactExtendedCheckpoint,String>{
    if !matches!(expectation.authority,AuthorityExpectation::Solo){
        return Err("compact extended checkpoint currently supports actual Solo only".into());
    }
    let limit=max_bytes.min(MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES);
    let frame=parse_extended_frame(bytes,MAGIC,MAX_COMPACT_CHECKPOINT_BYTES,limit)?;
    // Select frozen profile independently of the untrusted file. The actual
    // decoded empty catalogue is checked again, so changing balancing while
    // reading cannot turn the old paid metadata into new terms.
    let config=ForestEconomy::load_for_extended(context.asset_root,profiles.configured_heat)?;
    let identity=validated_compact_extended_identity(context,&config,profiles)?;
    drop(config);
    let core=global_checkpoint::decode_compact_extended_core(frame.core(),context,profiles.configured_heat,
        expectation,limits,MAX_COMPACT_CHECKPOINT_BYTES,identity.fingerprint())?;
    let sections=frame.decode_sections()?;
    Ok(CompactExtendedCheckpoint{core,sections})
}
fn world_and_source(cp:&CompactExtendedCheckpoint)->Result<(WorldIdentity,u64),String>{
    let (_,_,_,source,profile)=cp.core.extended_core_parts()?;
    let world=cp.sections.ledger.world;
    if world.epoch==0||world.profile!=profile{return Err("compact extended envelope/core world mismatch".into());}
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
    let (prepared,wallet,bits,frontier,profile)=cp.core.extended_core_parts()?;
    let (world,source)=world_and_source(cp)?;
    let identity=validated_compact_extended_identity(context,&prepared.economy,profiles)?;
    if world!=expected_world||source!=frontier||profile!=identity.fingerprint()
        ||!identity.compact_solo_storage(){
        return Err("foreign actual compact extended immutable profile/frontier".into());
    }
    let sections=cp.sections.read();
    let mode=validate_extended_sections_binding(context,profiles,sections,expected_world,expectation,
        frontier,None)?;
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
    let core=global_checkpoint::finish_compact_extended_core(cp.core,economy)?;
    let RestoredExtendedSections{ledger,industry,research,garage,stats,time}=domains;
    Ok(CompactExtendedLoaded{core,ledger,industry,research,garage,stats,time})
}
fn read_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,expectation:CheckpointExpectation,
    limits:CompactFrostLimits,max_bytes:usize,
)->Result<CompactExtendedCheckpoint,String>{
    let limit=max_bytes.min(MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES);
    let bytes=global_checkpoint::read_checkpoint_bytes_for_extension(path,limit,COMPACT_EXTENDED_CHECKPOINT_EXTENSION)?;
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
    let expectation=CheckpointExpectation{minimum_source_sequence:minimum_source.max(prior.source),..CheckpointExpectation::solo()};
    let next=read_checkpoint(path,context,profiles,expectation,limits,max_bytes)?;
    let checked=validate_payload(&next,context,profiles,prior.world,expectation,witness)?;
    global_checkpoint::validate_compact_extended_read_successor(&prior.core,&next.core)?;
    validate_extended_sections_successor(prior.sections.read(),next.sections.read())?;
    finish(next,checked)
}

fn same_sections(a:ExtendedSectionsRead<'_>,b:ExtendedSectionsRead<'_>)->Result<bool,String>{
    // Exact canonical typed metadata roundtrip, bounded domain payloads
    // only; don't clone/re-encode the whole physical Frost to compare.
    Ok(a.industry==b.industry&&a.research==b.research&&a.stats==b.stats&&a.station==b.station
        &&encode_required(a.ledger)?==encode_required(b.ledger)?
        &&encode_optional(a.garage)?==encode_optional(b.garage)?
        &&encode_optional(a.time.as_ref())?==encode_optional(b.time.as_ref())?
        &&encode_optional(a.storage_power)?==encode_optional(b.storage_power)?)
}
pub(crate) fn write_compact_extended_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,read:&CompactExtendedCheckpointRead<'_>,
    limits:CompactFrostLimits,max_bytes:usize,witness:&impl ExtendedSceneWitness,
)->Result<(),String>{
    write_checkpoint(path,context,profiles,read,limits,max_bytes,witness,true)
}
pub(crate) fn write_compact_extended_checkpoint_new(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,read:&CompactExtendedCheckpointRead<'_>,
    limits:CompactFrostLimits,max_bytes:usize,witness:&impl ExtendedSceneWitness,
)->Result<(),String>{
    write_checkpoint(path,context,profiles,read,limits,max_bytes,witness,false)
}
fn write_checkpoint(
    path:&Path,context:&CheckpointContext<'_>,profiles:&ExtendedProfiles,read:&CompactExtendedCheckpointRead<'_>,
    limits:CompactFrostLimits,max_bytes:usize,witness:&impl ExtendedSceneWitness,allow_existing:bool,
)->Result<(),String>{
    global_checkpoint::explicit_path_for_extension(path,COMPACT_EXTENDED_CHECKPOINT_EXTENSION)?;
    let limit=max_bytes.min(MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES);
    let bytes=encode_checkpoint(read,limits,limit)?;
    let expectation=CheckpointExpectation{minimum_source_sequence:read.source,..CheckpointExpectation::solo()};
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
        COMPACT_EXTENDED_CHECKPOINT_EXTENSION,|old_bytes|{
            let old_expectation=CheckpointExpectation::solo();
            let old=parse_checkpoint(old_bytes,context,profiles,old_expectation,limits,limit)?;
            drop(validate_payload(&old,context,profiles,read.world,old_expectation,witness)?);
            global_checkpoint::validate_compact_extended_core_successor(&old.core,&candidate.core)?;
            validate_extended_sections_successor(old.sections.read(),candidate.sections.read())
        })
}
