//! E289 explicit private size-selection envelope. V1 invitations keep their
//! original parser and geometry. V2 carries a bounded untrusted prebootstrap
//! hint for reconstructing the exact selected host profile locally. It is not
//! authentication and does not add a competing authority or a network mode.
use crate::{
    global_save_adapter::{GlobalSaveProfile,planet_size::{PlanetSize,PlanetSizeProfile,PlanetSizeProfiles,PLANET_SIZE_PROFILE_VERSION,CURATED_PLANET_SIZE_PROFILE_VERSION}},
    preview_coop::{JoinTicket,TransportScope},
    product_startup::{ProductJoinSource,ProductInviteTarget,ProductPrebootstrapJoinSource},
    replica::WorldIdentity,
};
use std::{fs::{self,File,Metadata,OpenOptions},io::{Read,Write},path::{Path,PathBuf}};

const MAGIC: &str = "FOREST_SESSION_JOIN_V2";
const LEGACY_MAGIC: &str = "FOREST_SESSION_JOIN_V1";
const MAX_BYTES: usize = 1024;
const LINES: usize = 18;

/// Private capability + independently checked local selection. Do not derive
/// Debug or expose the raw token. A client with a valid-looking hint is not
/// yet a recognized member of any world.
pub(super) struct SelectedJoinTicket {
    ticket: JoinTicket,
    size: PlanetSizeProfile,
    seed: u64,
    layout_digest: [u8;32],
}
impl SelectedJoinTicket {
    pub(super) fn size(&self) -> PlanetSizeProfile { self.size }
    pub(super) fn seed(&self) -> u64 { self.seed }
    /// A claimed epoch/profile to pass into the existing checked constructor.
    /// The epoch comes from the actual Host; the fingerprint must be validated
    /// independently from the local typed frozen economy/scene/size terms.
    pub(super) fn claimed_world(&self) -> WorldIdentity { self.ticket.world }
    /// Validate the detached prebootstrap layout before handing the typed
    /// JoinTicket to the existing *canonical* Guest owner constructor. That
    /// constructor MUST still compute and match the actual full network
    /// fingerprint and perform real Host authentication before connecting or
    /// publishing state. Never use this result to bypass it via a raw socket.
    pub(super) fn ticket_for_profile(&self,local:&GlobalSaveProfile)->Result<JoinTicket,String>{
        let identity=local.identity();
        if !local.requires_compact_frost() || local.selected_size()!=Some(self.size)
            || identity.seed!=self.seed || !self.size.matches_geometry(identity.radius_m,local.face_resolution())
            || identity.layout.recipe_digest!=self.layout_digest {
            return Err("private selected world invitation differs from the locally reconstructed profile".into());
        }
        Ok(self.ticket)
    }
    /// If the caller has already built the exact checked local coop authority,
    /// additionally compare its complete network identity before delivery.
    pub(super) fn verify_world(&self,local:&GlobalSaveProfile,expected:WorldIdentity)->Result<JoinTicket,String>{
        let ticket=self.ticket_for_profile(local)?;
        if expected!=ticket.world {return Err("selected invitation differs from the validated network world".into());}
        Ok(ticket)
    }
}

fn encode_hex(bytes:&[u8])->String{
    bytes.iter().map(|b|format!("{b:02x}")).collect()
}
fn decode_hex<const N:usize>(text:&str)->Option<[u8;N]>{
    if text.len()!=N*2 || !text.as_bytes().iter().all(u8::is_ascii_hexdigit){return None;}
    let mut result=[0;N];
    for (i,b) in result.iter_mut().enumerate(){*b=u8::from_str_radix(&text[2*i..2*i+2],16).ok()?;}
    Some(result)
}
fn decimal<T:std::str::FromStr+ToString>(text:&str)->Option<T>{
    text.parse::<T>().ok().filter(|v|v.to_string()==text)
}
// The envelope version and the selected terrain/layout recipe version are
// independent. Reconstruct only from the explicit frozen size key + version;
// equal radius/raster cannot distinguish historical and curated worlds.
fn selected_profile(sizes:&PlanetSizeProfiles,size:PlanetSize,version:u32)->Result<PlanetSizeProfile,String>{
    let original=sizes.get(size);
    match version {
        PLANET_SIZE_PROFILE_VERSION=>Ok(original),
        CURATED_PLANET_SIZE_PROFILE_VERSION=>Ok(original.with_curated_layout()),
        _=>Err("unsupported private selected world recipe version".into()),
    }
}
fn encode_body(size:PlanetSizeProfile,seed:u64,layout_digest:[u8;32],ticket:JoinTicket)->String{
    let layout=size.layout_settings();
    let entries=[MAGIC.to_owned(),ticket.scope().label().to_owned(),ticket.address.to_string(),
        ticket.world.epoch.to_string(),ticket.world.profile.to_string(),ticket.token_hex(),
        size.size().key().to_owned(),size.version().to_string(),seed.to_string(),
        format!("{:016x}",size.radius_m().to_bits()),size.face_resolution().to_string(),
        size.terrain_recipe().biome_version().to_string(),size.compact_snapshot_version().to_string(),
        layout.graph_face_side.to_string(),layout.village_count.to_string(),layout.additional_links.to_string(),
        layout.vegetation_subdivisions.to_string(),encode_hex(&layout_digest)];
    entries.join("\n")+"\n"
}
/// Only V2 is parsed here. A V1 header dispatches to the caller's unchanged
/// strict legacy reader, even if its remaining bytes are malformed. A V2
/// mismatch never silently falls back to V1 or to a default Medium sphere.
fn parse_body(contents:&[u8],scope:TransportScope,sizes:&PlanetSizeProfiles)->Result<Option<SelectedJoinTicket>,String>{
    if contents.len()>MAX_BYTES{return Err("private selected join file exceeds size limit".into());}
    let text=std::str::from_utf8(contents).map_err(|_|"invalid private selected join file")?;
    if text.lines().next()==Some(LEGACY_MAGIC){return Ok(None);}
    if !text.is_ascii()||!text.ends_with('\n') {return Err("invalid private selected join file framing".into());}
    let lines:Vec<_>=text.lines().collect();
    if lines.len()!=LINES||lines[0]!=MAGIC||lines[1]!=scope.label(){
        return Err("private selected join file version or explicitly selected scope mismatch".into());
    }
    let address=lines[2].parse().map_err(|_|"invalid private selected join address")?;
    let epoch=decimal::<u64>(lines[3]).ok_or("invalid private selected join epoch")?;
    let profile=decimal::<u64>(lines[4]).ok_or("invalid private selected join profile")?;
    let size=selected_profile(sizes,PlanetSize::from_key(lines[6]).ok_or("invalid private selected size identifier")?,
        decimal::<u32>(lines[7]).ok_or("invalid private selected world recipe version")?)?;
    let seed=decimal::<u64>(lines[8]).ok_or("invalid private selected world seed")?;
    let radius_bits=u64::from_be_bytes(decode_hex::<8>(lines[9]).ok_or("invalid private selected world radius")?);
    let layout=size.layout_settings();
    if radius_bits!=size.radius_m().to_bits()
        || decimal::<u32>(lines[10])!=Some(size.face_resolution())
        || decimal::<u32>(lines[11])!=Some(size.terrain_recipe().biome_version())
        || decimal::<u16>(lines[12])!=Some(size.compact_snapshot_version())
        || decimal::<u16>(lines[13])!=Some(layout.graph_face_side)
        || decimal::<u16>(lines[14])!=Some(layout.village_count)
        || decimal::<u16>(lines[15])!=Some(layout.additional_links)
        || decimal::<u8>(lines[16])!=Some(layout.vegetation_subdivisions) {
        return Err("private selected join file conflicts with local frozen size terms".into());
    }
    let layout_digest=decode_hex::<32>(lines[17]).filter(|d|*d!=[0;32])
        .ok_or("invalid private selected layout digest")?;
    // Existing scope, epoch/profile and token validation: never reproduce the
    // private input/materialized capability in diagnostics, even on failure.
    let ticket=JoinTicket::from_hex_scoped(address,WorldIdentity{epoch,profile},lines[5],scope)
        .map_err(|_|"invalid private selected join capability")?;
    Ok(Some(SelectedJoinTicket{ticket,size,seed,layout_digest}))
}

fn regular_metadata(metadata:&Metadata)->bool{
    if !metadata.file_type().is_file()||metadata.file_type().is_symlink(){return false;}
    #[cfg(windows)]{
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes()&0x400!=0 {return false;}// FILE_ATTRIBUTE_REPARSE_POINT
    }
    true
}
fn same_file_stamp(a:&Metadata,b:&Metadata)->bool{
    if !regular_metadata(a)||!regular_metadata(b)||a.len()!=b.len()
        ||a.modified().ok().zip(b.modified().ok()).is_none_or(|(a,b)|a!=b){return false;}
    #[cfg(unix)]{
        use std::os::unix::fs::MetadataExt;
        if a.dev()!=b.dev()||a.ino()!=b.ino(){return false;}
    }
    true
}
/// Explicit current-user candidate invite path; never search for an invite.
/// Read once into bounded memory. The caller retains the parsed hint across
/// world generation, rather than reading a possibly changed file at connect.
fn read_private_envelope(path:&Path)->Result<Vec<u8>,String>{
    let path=super::private_join_path(path)?;
    let resolved=fs::canonicalize(&path).map_err(|_|"private selected join file unavailable")?;
    if resolved!=path {return Err("private selected join file must not be redirected".into());}
    let before=fs::symlink_metadata(&path).map_err(|_|"private selected join file unavailable")?;
    if !regular_metadata(&before)||before.len()>MAX_BYTES as u64{return Err("invalid private selected join file type or size".into());}
    let mut options=OpenOptions::new();options.read(true);
    // Do not follow a substituted reparse target between validation and open.
    #[cfg(windows)]{use std::os::windows::fs::OpenOptionsExt; options.custom_flags(0x0020_0000);}
    let file:File=options.open(&path).map_err(|_|"private selected join file unavailable")?;
    let opened=file.metadata().map_err(|_|"private selected join metadata unavailable")?;
    if !same_file_stamp(&before,&opened){return Err("private selected join file changed before read".into());}
    let mut bytes=Vec::new();
    (&file).take((MAX_BYTES+1) as u64).read_to_end(&mut bytes).map_err(|_|"invalid private selected join file")?;
    let after=fs::symlink_metadata(&path).map_err(|_|"private selected join file unavailable")?;
    let opened_after=file.metadata().map_err(|_|"private selected join metadata unavailable")?;
    if !same_file_stamp(&before,&after)||!same_file_stamp(&before,&opened_after)
        ||fs::canonicalize(&path).ok().as_ref()!=Some(&path)||bytes.len() as u64!=before.len(){
        return Err("private selected join file changed during read".into());
    }
    Ok(bytes)
}
pub(super) fn read_selected_join_ticket(path:&Path,scope:TransportScope,sizes:&PlanetSizeProfiles)->Result<Option<SelectedJoinTicket>,String>{
    parse_body(&read_private_envelope(path)?,scope,sizes)
}
/// Bootstrap convenience with lazy typed-table loading. A historical V1
/// file has no dependency on the E289 TOML table at all; the old parser still
/// checks all its fields. A malformed V2 cannot fall back to another size.
pub(super) fn read_selected_join_ticket_from_assets(path:&Path,scope:TransportScope,asset_root:&Path)->Result<Option<SelectedJoinTicket>,String>{
    let bytes=read_private_envelope(path)?;
    let header=std::str::from_utf8(&bytes).map_err(|_|"invalid private selected join file")?.lines().next();
    match header{
        Some(LEGACY_MAGIC)=>Ok(None),
        Some(MAGIC)=>parse_body(&bytes,scope,&PlanetSizeProfiles::load(asset_root)?),
        _=>Err("unknown private join file version".into()),
    }
}
/// The normal-product route accepts only an opaque previously checked
/// Known Folder source. No candidate ENV/HOME resolver, arbitrary path,
/// file discovery or V1 fallback is permitted. The invitation is still an
/// untrusted capability hint until the existing canonical Guest constructor
/// independently freezes the full world identity and authenticates Host.
// Sealed native reader: only the two actual typed approved private sources
// can use this bounded envelope read. The ordinary candidate path stays apart.
trait ExactProductInviteSource{
    fn revalidate(&self)->Result<&Path,String>;
    fn check_metadata(&self,meta:&Metadata)->Result<(),String>;
}
impl ExactProductInviteSource for ProductJoinSource{
    fn revalidate(&self)->Result<&Path,String>{ProductJoinSource::revalidate(self)}
    fn check_metadata(&self,meta:&Metadata)->Result<(),String>{ProductJoinSource::check_metadata(self,meta)}
}
impl ExactProductInviteSource for ProductPrebootstrapJoinSource{
    fn revalidate(&self)->Result<&Path,String>{ProductPrebootstrapJoinSource::revalidate(self)}
    fn check_metadata(&self,meta:&Metadata)->Result<(),String>{ProductPrebootstrapJoinSource::check_metadata(self,meta)}
}
fn read_approved_product_envelope(source:&impl ExactProductInviteSource)->Result<Vec<u8>,String>{
    let path=source.revalidate()?.to_path_buf();
    let before=fs::symlink_metadata(&path).map_err(|_|"private selected product join file unavailable")?;
    source.check_metadata(&before)?;
    let mut options=OpenOptions::new();options.read(true);
    #[cfg(windows)]{use std::os::windows::fs::OpenOptionsExt; options.custom_flags(0x0020_0000);}
    let file=options.open(&path).map_err(|_|"private selected product join file unavailable")?;
    let opened=file.metadata().map_err(|_|"private selected product join metadata unavailable")?;
    source.check_metadata(&opened)?;
    if !same_file_stamp(&before,&opened){return Err("private selected product join file changed before read".into());}
    let mut bytes=Vec::new();
    (&file).take((MAX_BYTES+1) as u64).read_to_end(&mut bytes).map_err(|_|"invalid private selected product join file")?;
    // Revalidate the actual typed source again before releasing any parsed
    // capability. Compare both opened handle and current path observations.
    if source.revalidate()?!=path.as_path(){return Err("private selected product join source changed".into());}
    let after=fs::symlink_metadata(&path).map_err(|_|"private selected product join file unavailable")?;
    let opened_after=file.metadata().map_err(|_|"private selected product join metadata unavailable")?;
    source.check_metadata(&after)?;source.check_metadata(&opened_after)?;
    if !same_file_stamp(&before,&after)||!same_file_stamp(&before,&opened_after)||bytes.len() as u64!=before.len(){
        return Err("private selected product join file changed during read".into());
    }
    Ok(bytes)
}
pub(super) fn read_product_selected_join_ticket(source:&ProductJoinSource,scope:TransportScope,
    sizes:&PlanetSizeProfiles)->Result<SelectedJoinTicket,String>{
    let required=source.size_profile();
    if selected_profile(sizes,required.size(),required.version())?!=required{return Err("selected product invitation uses a foreign local size table".into());}
    let bytes=read_approved_product_envelope(source)?;
    let hint=parse_body(&bytes,scope,sizes)?.ok_or("selected product world requires V2 private invitation")?;
    source.check_selected_world(hint.size(),hint.seed(),hint.claimed_world().profile)?;Ok(hint)
}
/// Real normal pre-world route. Read the one explicit private bounded V2
/// envelope before sampling any terrain; compare independently compiled
/// size/seed and Host profile here. Keep this parsed capability across actual
/// world generation; do not reread a potentially changed invitation to join.
pub(super) fn read_product_prebootstrap_join_ticket(source:&ProductPrebootstrapJoinSource,scope:TransportScope,
    sizes:&PlanetSizeProfiles)->Result<SelectedJoinTicket,String>{
    let bytes=read_approved_product_envelope(source)?;
    let hint=parse_body(&bytes,scope,sizes)?.ok_or("selected product world requires V2 private invitation")?;
    source.check_selected_world(hint.size(),hint.seed(),hint.claimed_world().profile)?;Ok(hint)
}

/// Create the explicit selected-world invitation from current actual Host
/// authority, not a local size preference or a fabricated profile token.
/// The exact canonical save profile accompanies the ticket, but clients still
/// verify their own current complete fingerprint and existing authentication.
fn validated_selected_body(ticket:JoinTicket,profile:&GlobalSaveProfile,expected:WorldIdentity)->Result<String,String>{
    let size=profile.selected_size().ok_or("selected join invitation requires actual selected world")?;
    let identity=profile.identity();
    if expected!=ticket.world||expected.epoch==0||expected.profile==0||!profile.requires_compact_frost()
        ||!size.matches_geometry(identity.radius_m,profile.face_resolution())||identity.layout.recipe_digest==[0;32]{
        return Err("selected join invitation does not match actual Host world".into());
    }
    ticket.scope().validate_join(ticket.address)?;
    let body=encode_body(size,identity.seed,identity.layout.recipe_digest,ticket);
    if body.len()>MAX_BYTES{return Err("private selected join envelope exceeds size limit".into());}
    Ok(body)
}
pub(super) fn write_selected_join_ticket(path:&Path,ticket:JoinTicket,profile:&GlobalSaveProfile,expected:WorldIdentity)->Result<(),String>{
    let body=validated_selected_body(ticket,profile,expected)?;
    let path=super::private_join_path(path)?;
    let mut options=OpenOptions::new();options.write(true).create_new(true);
    #[cfg(unix)]{use std::os::unix::fs::OpenOptionsExt;options.mode(0o600);}
    let mut file=options.open(&path).map_err(|_|"private selected join file could not be created without overwrite")?;
    file.write_all(body.as_bytes()).and_then(|_|file.sync_all()).map_err(|_|"private selected join file write failed".into())
}

/// Selected approved product write: exact typed one-use target from the
/// compiled cohort's matching size, seed and Host authority. No environment
/// resolver and no path chosen from a capability. Existing V1 writer remains
/// separate. Return only the created filename after a bounded synced write.
pub(super) fn write_product_selected_join_ticket(target:ProductInviteTarget,ticket:JoinTicket,
    profile:&GlobalSaveProfile,expected:WorldIdentity)->Result<PathBuf,String>{
    let size=profile.selected_size().ok_or("actual selected product Host size unavailable")?;
    target.check_selected_world(size,profile.identity().seed,expected.profile)?;
    let body=validated_selected_body(ticket,profile,expected)?;
    let path=target.revalidate()?.to_path_buf();
    let mut options=OpenOptions::new();options.write(true).create_new(true);
    #[cfg(unix)]{use std::os::unix::fs::OpenOptionsExt;options.mode(0o600);}
    #[cfg(windows)]{use std::os::windows::fs::OpenOptionsExt;options.custom_flags(0x0020_0000);}
    let mut file=options.open(&path).map_err(|_|"private selected product join file could not be created without overwrite")?;
    file.write_all(body.as_bytes()).and_then(|_|file.sync_all()).map_err(|_|"private selected product join file write failed")?;
    // The target revalidation is intentionally create-new-only, so after
    // creation validate the actual opened handle/path without attempting to
    // use that one-use capability a second time.
    let opened=file.metadata().map_err(|_|"private selected product join metadata unavailable")?;
    let actual=fs::symlink_metadata(&path).map_err(|_|"private selected product join metadata unavailable")?;
    if !same_file_stamp(&opened,&actual)||actual.len()!=body.len() as u64
        ||fs::canonicalize(&path).ok().as_ref()!=Some(&path){
        return Err("private selected product join file changed during write".into());
    }
    Ok(path)
}

#[cfg(test)]
mod tests{
    use super::*;
    fn sizes()->PlanetSizeProfiles{PlanetSizeProfiles::from_toml(include_str!("../../assets/balancing.toml")).unwrap()}
    fn fake_ticket()->JoinTicket{
        JoinTicket::from_hex_scoped("127.0.0.1:32123".parse().unwrap(),WorldIdentity{epoch:7,profile:25},
            "01010101010101010101010101010101",TransportScope::LocalOnly).unwrap()
    }
    #[test]
    fn strict_v2_hint_parses_all_sizes_and_rejects_mismatched_metadata(){
        let table=sizes();
        for size in table.iter().flat_map(|p|[p,p.with_curated_layout()]){
            let ticket=fake_ticket();let body=encode_body(size,42,[3;32],ticket);
            let selected=parse_body(body.as_bytes(),TransportScope::LocalOnly,&table).unwrap().unwrap();
            assert_eq!(selected.size(),size);assert_eq!(selected.seed(),42);
            assert_eq!(selected.claimed_world(),ticket.world);assert_eq!(selected.layout_digest,[3;32]);
            assert_eq!(selected.ticket.token_hex(),ticket.token_hex());
            assert_eq!(encode_body(selected.size(),selected.seed(),selected.layout_digest,selected.ticket),body);
            // Every frozen physical field is identical to V1. Only the actual
            // recipe marker changes, never envelope, address or capability bytes.
            let historical=encode_body(table.get(size.size()),42,[3;32],ticket);
            assert_eq!(body.lines().enumerate().filter(|(i,_)|*i!=7).collect::<Vec<_>>(),historical.lines().enumerate().filter(|(i,_)|*i!=7).collect::<Vec<_>>());
            for version in ["0","3","02","-1","4294967296"]{
                let mut lines:Vec<_>=body.lines().collect();lines[7]=version;
                assert!(parse_body((lines.join("\n")+"\n").as_bytes(),TransportScope::LocalOnly,&table).is_err());
            }
            let mut lines:Vec<_>=body.lines().collect();lines[6]=if size.size()==PlanetSize::Small{"large"}else{"small"};
            assert!(parse_body((lines.join("\n")+"\n").as_bytes(),TransportScope::LocalOnly,&table).is_err());
            for i in [3usize,4,5,6,7,9,10,11,12,13,14,15,16,17]{
                let mut lines:Vec<_>=body.lines().collect();lines[i]="invalid";
                let corrupt=lines.join("\n")+"\n";
                assert!(parse_body(corrupt.as_bytes(),TransportScope::LocalOnly,&table).is_err());
            }
            assert!(parse_body(body.as_bytes(),TransportScope::TrustedLan,&table).is_err());
            assert!(parse_body((body.clone()+"extra\n").as_bytes(),TransportScope::LocalOnly,&table).is_err());
            assert!(parse_body(&body.as_bytes()[..body.len()-1],TransportScope::LocalOnly,&table).is_err());
            assert!(parse_body(body.replace("\n","\r\n").as_bytes(),TransportScope::LocalOnly,&table).unwrap().is_some());
        }
        assert!(parse_body(&vec![b'x';MAX_BYTES+1],TransportScope::LocalOnly,&table).is_err());
        // V1 is dispatched, not accepted or reconstructed by the new parser.
        assert!(parse_body(b"FOREST_SESSION_JOIN_V1\n",TransportScope::LocalOnly,&table).unwrap().is_none());
        assert!(parse_body(b"FOREST_SESSION_JOIN_V3\n",TransportScope::LocalOnly,&table).is_err());
    }
    #[test]
    fn curated_hint_matches_only_actual_curated_layout_and_world(){
        let table=sizes();let historical=table.get(PlanetSize::Small);let curated=historical.with_curated_layout();
        let original_terrain=historical.terrain(42).unwrap();let original_layout=crate::layout::ForestLayout::new(&original_terrain,historical.layout_settings()).unwrap();
        let original_profile=crate::global_save_adapter::global_save_profile(&original_terrain,&original_layout,0.15).unwrap();
        let curated_terrain=curated.terrain(42).unwrap();let curated_layout=crate::layout::ForestLayout::new(&curated_terrain,curated.layout_settings()).unwrap();
        let curated_profile=crate::global_save_adapter::global_save_profile(&curated_terrain,&curated_layout,0.15).unwrap();
        assert_eq!(curated_profile.selected_size(),Some(curated));assert_eq!(original_profile.selected_size(),Some(historical));
        assert!(curated.matches_geometry(original_profile.identity().radius_m,original_profile.face_resolution()));
        let digest=curated_profile.identity().layout.recipe_digest;
        assert_ne!(digest,original_profile.identity().layout.recipe_digest);
        let ticket=fake_ticket();let body=validated_selected_body(ticket,&curated_profile,ticket.world).unwrap();
        let hint=parse_body(body.as_bytes(),TransportScope::LocalOnly,&table).unwrap().unwrap();
        assert_eq!(hint.size(),curated);assert!(hint.verify_world(&curated_profile,ticket.world).is_ok());
        assert!(hint.ticket_for_profile(&original_profile).is_err());
        assert!(hint.verify_world(&curated_profile,WorldIdentity{epoch:8,profile:25}).is_err());
        assert!(hint.verify_world(&curated_profile,WorldIdentity{epoch:7,profile:26}).is_err());
        // A plausible relabelled hint is still untrusted. It must not pass even
        // when the radius/raster and all other version-independent terms match.
        for (size,seed,hash) in [(historical,42,digest),(curated,43,digest),(curated,42,[9;32]),(table.get(PlanetSize::Medium).with_curated_layout(),42,digest)]{
            let bad=encode_body(size,seed,hash,ticket);
            let bad_hint=parse_body(bad.as_bytes(),TransportScope::LocalOnly,&table).unwrap().unwrap();
            assert!(bad_hint.verify_world(&curated_profile,ticket.world).is_err());
        }
        let old_body=validated_selected_body(ticket,&original_profile,ticket.world).unwrap();
        let old_hint=parse_body(old_body.as_bytes(),TransportScope::LocalOnly,&table).unwrap().unwrap();
        assert_eq!(old_hint.size(),historical);assert!(old_hint.verify_world(&original_profile,ticket.world).is_ok());
        assert!(old_hint.verify_world(&curated_profile,ticket.world).is_err());
    }
    #[test]
    fn base_world_must_match_before_the_existing_auth_constructor(){
        let table=sizes();let size=table.get(PlanetSize::Medium);
        let terrain=size.terrain(42).unwrap();
        let layout=crate::layout::ForestLayout::new(&terrain,size.layout_settings()).unwrap();
        let profile=crate::global_save_adapter::global_save_profile(&terrain,&layout,0.15).unwrap();
        let ticket=fake_ticket();let body=validated_selected_body(ticket,&profile,ticket.world).unwrap();
        assert_eq!(body,encode_body(size,42,profile.identity().layout.recipe_digest,ticket));
        assert!(validated_selected_body(ticket,&profile,WorldIdentity{epoch:7,profile:26}).is_err());
        let hint=parse_body(body.as_bytes(),TransportScope::LocalOnly,&table).unwrap().unwrap();
        assert_eq!(hint.ticket_for_profile(&profile).unwrap().world,ticket.world);
        assert!(hint.verify_world(&profile,WorldIdentity{epoch:7,profile:26}).is_err());
        let wrong=encode_body(size,43,profile.identity().layout.recipe_digest,ticket);
        assert!(parse_body(wrong.as_bytes(),TransportScope::LocalOnly,&table).unwrap().unwrap().ticket_for_profile(&profile).is_err());
        let wrong=encode_body(size,42,[9;32],ticket);
        assert!(parse_body(wrong.as_bytes(),TransportScope::LocalOnly,&table).unwrap().unwrap().ticket_for_profile(&profile).is_err());
        // The fake test token is not connected or authenticated. This test
        // only demonstrates that untrusted prebootstrap hints are checked.
    }
}
