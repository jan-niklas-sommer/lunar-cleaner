//! E265/E271 isolated normal product bootstrap policy and typed private-path
//! prerequisites. No registered/active product start: the complete same-world
//! HD Solo/Host/Guest and real acceptance still do not exist. No environment/
//! descriptor can opt in.
use std::{env,fs::{self,File,Metadata},io::{ErrorKind,Read},path::{Component,Path,PathBuf}};
use crate::global_save_adapter::planet_size::{PlanetSize,PlanetSizeProfile,PlanetSizeProfiles};
use crate::global_extended_checkpoint::{COMPACT_EXTENDED_CHECKPOINT_EXTENSION,COMPACT_EXTENDED_HOST_HD_COMBINED_GENERATOR_V19_CHECKPOINT_EXTENSION};
#[path="product_platform_folders.rs"]
mod product_platform_folders;

// No migration from candidate, archive or the former dormant v1 paths.
const DATA_NAMESPACE:[&str;3]=["Eisplanet","ForestSurfaceV1","ProductData-v2"];
const ASSET_MANIFEST:&str="forest/asset-manifest.json";
const BALANCING:&str="balancing.toml";
const MAX_MANIFEST_BYTES:usize=4*1024*1024;
const MAX_BALANCING_BYTES:usize=1024*1024;
const MAX_TRACK_TERMS_BYTES:usize=16*1024;
const MAX_GENERATOR_TERMS_BYTES:usize=1024;
// Bounded selected-world V2 envelope. The eventual typed native reader
// must independently validate the complete contents before authentication.
const MAX_JOIN_BYTES:u64=1024;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum ProductRole{Solo,Host,Guest}
/// Actual selected capability readback, not a second owner or a way to
/// declare a candidate approved. The caller must take these values from the
/// genuine frozen role/profile and verified original model banks. Robot
/// terms are the exact canonical FrozenRobotTrackProfile bytes, not a name,
/// filename, pose, or boolean substitute for the original support recipe.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct ProductCapabilities<'a>{
    pub tree_tag:u64,
    pub fleet_tag:Option<u64>,
    pub robot_track_terms:Option<&'a [u8]>,
    pub generator_terms:Option<&'a [u8]>,
    pub configured_heat:bool,
    pub station:bool,pub industry:bool,pub storage_power:bool,pub jetpack:bool,
    pub research:bool,pub progress_stats:bool,pub world_time:bool,
}
impl ProductCapabilities<'_>{
    fn complete(self)->bool{
        self.tree_tag!=0&&self.fleet_tag.is_some_and(|tag|tag!=0)
            &&self.robot_track_terms.is_some_and(|terms|!terms.is_empty()&&terms.len()<=MAX_TRACK_TERMS_BYTES)
            &&self.generator_terms.is_some_and(|terms|!terms.is_empty()&&terms.len()<=MAX_GENERATOR_TERMS_BYTES)
            &&self.configured_heat&&self.station&&self.industry&&self.storage_power&&self.jetpack
            &&self.research&&self.progress_stats&&self.world_time
    }
}
#[derive(Clone,Copy)]
struct RoleTerms{profile:u64,checkpoint_extension:&'static str,capabilities:ProductCapabilities<'static>}
/// Expected compiled role cohort, NOT an actual world, a verified peer, or a
/// factory for a second authority. Only the already approved startup mints
/// it. Both roles share original asset capabilities but retain their own
/// existing actual profile/codec; Guest is the Host's read-only role.
#[derive(Clone,Copy)]
pub(crate) struct ProductRoleProfiles{size:PlanetSizeProfile,seed:u64,solo:RoleTerms,host_guest:RoleTerms}
impl ProductRoleProfiles{
    pub(crate) fn size_profile(self)->PlanetSizeProfile{self.size}
    pub(crate) fn seed(self)->u64{self.seed}
    /// Independently validate the real selected terrain/save/peer terms
    /// before the exact role fingerprint and capability admission check.
    pub(crate) fn check_world_selection(self,size:PlanetSizeProfile,seed:u64)->Result<(),String>{
        if self.size!=size||self.seed!=seed{return Err("actual selected world differs from the compiled size/seed cohort".into());}
        Ok(())
    }
    fn terms(self,role:ProductRole)->RoleTerms{match role{ProductRole::Solo=>self.solo,ProductRole::Host|ProductRole::Guest=>self.host_guest}}
    pub(crate) fn check_owner_codec(self,role:ProductRole,actual_extension:&str)->Result<(),String>{
        if role==ProductRole::Guest||self.terms(role).checkpoint_extension!=actual_extension{
            return Err("actual selected owner codec differs from the approved product role".into());
        }Ok(())
    }
    /// From the real original HD tree/Fleet and exact verified robot support
    /// tokens, before creating any role. Does not prove runtime/native import,
    /// geometry readiness, gameplay or authenticated peer admission.
    pub(crate) fn check_original_models(self,tree_tag:u64,fleet_tag:u64,robot_terms:&[u8])->Result<(),String>{
        if [self.solo,self.host_guest].iter().any(|r|!r.capabilities.complete()
            ||r.capabilities.tree_tag!=tree_tag||r.capabilities.fleet_tag!=Some(fleet_tag)
            ||r.capabilities.robot_track_terms!=Some(robot_terms)){
            return Err("actual verified original model banks differ from the approved product roles".into());
        }Ok(())
    }
    /// Exact same original gas-to-electric terms on every product role.
    /// A Solo-only generator candidate cannot make the V17 role complete.
    pub(crate) fn check_generator_terms(self,actual:&[u8])->Result<(),String>{
        if [self.solo,self.host_guest].iter().any(|r|!r.capabilities.complete()||r.capabilities.generator_terms!=Some(actual)){
            return Err("actual selected generator terms differ from approved product roles".into());}
        Ok(())
    }
    /// At the real chosen role admission, not merely from requested flags.
    pub(crate) fn check_actual_role(self,role:ProductRole,actual:ActualProductIdentity<'_>)->Result<(),String>{
        let expect=self.terms(role);
        if actual.profile!=expect.profile||!actual.capabilities.complete()||actual.capabilities!=expect.capabilities{
            return Err("actual owner/peer world, selected capabilities or original model banks differ from the compiled product cohort".into());
        }Ok(())
    }
}
/// A future reviewed compile-time release cohort. Only the actual verified
/// product build may fill it after the common acceptance. It is not parsed
/// from the package or generated from user-supplied flags. Role hashes are the
/// actual frozen owner profile readbacks, not new competing game identities.
struct ApprovedProduct{
    source_commit:&'static str,
    asset_manifest:&'static [u8],balancing:&'static [u8],
    sizes:[ApprovedSizeRoles;3],
}
/// Exactly one reviewed seed per selected geometry. The actual canonical
/// world fingerprint already includes this seed, its layout recipe and its
/// raster. Never reuse Medium's hash for Small/Large or guess a new seed.
#[derive(Clone,Copy)]
struct ApprovedSizeRoles{
    size:PlanetSize,seed:u64,solo:RoleTerms,host:RoleTerms,
}
// Deliberately absent: all three selected-size cohorts (six real Solo/Host
// role fingerprints, Host/Guest shared), same complete generator/robot power
// terms, and dynamic/native proof still require the joint E250 acceptance.
// Do not fill this from candidate descriptors, historical tests, arbitrary
// seeds, environment commands or nominal geometry alone.
static APPROVED_PRODUCT:Option<ApprovedProduct>=None;

/// The private Windows provider returns actual current-user Known Folder
/// results. No public injected-path or LOCALAPPDATA/USERPROFILE fallback.
#[derive(Debug)]
struct PlatformUserFolders{profile:PathBuf,local_app_data:PathBuf}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct ActualProductIdentity<'a>{
    pub profile:u64,pub capabilities:ProductCapabilities<'a>,
}
/// Exact approved install-root manifest and config read, plus the stable
/// explicitly isolated private namespace. Does not grant gameplay, construct
/// an owner, claim all asset bytes checked, or load a checkpoint.
pub(crate) struct ProductStartup{
    installation:PathBuf,asset_root:PathBuf,user_profile:PathBuf,data_root:PathBuf,world_root:PathBuf,
    approved:&'static ApprovedProduct,sizes:PlanetSizeProfiles,roles:ProductRoleProfiles,
}
#[derive(Debug,PartialEq,Eq)]
pub(crate) enum ProductSlot{Fresh(PathBuf),Continue(PathBuf),GuestOnly}
/// Only the already approved ProductStartup can mint this private root. It
/// owns no session, preference state, invite token or read/write operation.
#[derive(Clone)]
pub(crate) struct ProductPrivateRoot{
    profile:PathBuf,data:PathBuf,world:PathBuf,size:PlanetSizeProfile,seed:u64,host_profile:u64,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum ProductPreferenceKind{Language,Audio,Display,Controls}
impl ProductPreferenceKind{
    pub(crate) fn filename(self)->&'static str{match self{
        Self::Language=>"language.forest-language",Self::Audio=>"audio.forest-audio",
        Self::Display=>"display.forest-display",Self::Controls=>"controls.forest-controls",
    }}
    fn settings_v1(self)->bool{matches!(self,Self::Display|Self::Controls)}
}
#[derive(Clone)]
pub(crate) struct ProductPreferenceFile{root:ProductPrivateRoot,kind:ProductPreferenceKind,path:PathBuf}
pub(crate) struct ProductPreferences{
    pub language:ProductPreferenceFile,pub audio:ProductPreferenceFile,
    pub display:ProductPreferenceFile,pub controls:ProductPreferenceFile,
}
/// A new bounded random name in the approved private product root. It is not
/// an invitation, only a one-use create-new target for the real Host writer.
pub(crate) struct ProductInviteTarget{root:ProductPrivateRoot,path:PathBuf}
/// An explicitly selected regular private .forest-join file, not discovered
/// from the filesystem and not yet authenticated or parsed.
pub(crate) struct ProductJoinSource{root:ProductPrivateRoot,path:PathBuf}

/// Borrowed exact root/selected original bank terms from the already approved
/// installed cohort. This is not a verified asset bank itself. The actual
/// native constructor must run its existing verify_selected() on this root
/// and compare the current verified_root()/profile_tag() readback.
#[derive(Clone,Copy)]
pub(crate) struct ProductAssetInputs<'a>{root:&'a Path,tree_tag:u64}
impl<'a> ProductAssetInputs<'a>{
    pub(crate) fn root(self)->&'a Path{self.root}
    pub(crate) fn check_hd_bank_read(self,actual_root:Option<&Path>,actual_tag:Option<u64>)->Result<(),String>{
        if actual_root!=Some(self.root)||actual_tag!=Some(self.tree_tag){
            return Err("actual verified original HD bank differs from approved install root/terms".into());
        }
        Ok(())
    }
}

fn lowercase_hex_commit(s:&str)->bool{
    matches!(s.len(),40|64)&&s.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f'))
}
fn forest_checkpoint_extension(s:&str)->bool{
    s.len()<=96&&s.starts_with("forest-globe-")&&s.ends_with("-checkpoint")
        &&s.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-')
}
fn validate_approval(a:&ApprovedProduct)->Result<PlanetSizeProfiles,String>{
    if !lowercase_hex_commit(a.source_commit)
        ||a.asset_manifest.is_empty()||a.asset_manifest.len()>MAX_MANIFEST_BYTES
        ||a.balancing.is_empty()||a.balancing.len()>MAX_BALANCING_BYTES{return Err("invalid compiled product cohort".into());}
    let source=std::str::from_utf8(a.balancing).map_err(|_|"invalid compiled size configuration")?;
    let sizes=PlanetSizeProfiles::from_toml(source)?;
    let fleet=crate::fleet_profiles::FleetProfiles::from_toml(source)?;
    if !fleet.energy_free_players(){return Err("compiled product requires robot-only energy policy".into());}
    for size in sizes.iter(){fleet.clone().for_global_field(size.face_resolution())?;}
    let reference=a.sizes[0].solo.capabilities;
    let mut fingerprints=[0u64;6];
    for (i,(row,expected_size)) in a.sizes.iter().zip(PlanetSize::ALL).enumerate(){
        if row.size!=expected_size||sizes.get(expected_size).size()!=expected_size
            ||row.solo.profile==0||row.host.profile==0
            ||row.solo.checkpoint_extension!=COMPACT_EXTENDED_CHECKPOINT_EXTENSION
            ||row.host.checkpoint_extension!=COMPACT_EXTENDED_HOST_HD_COMBINED_GENERATOR_V19_CHECKPOINT_EXTENSION
            ||!forest_checkpoint_extension(row.solo.checkpoint_extension)||!forest_checkpoint_extension(row.host.checkpoint_extension)
            ||!row.solo.capabilities.complete()||!row.host.capabilities.complete()
            ||row.solo.capabilities!=reference||row.host.capabilities!=reference{
            return Err("invalid compiled product size/role cohort".into());
        }
        for (offset,profile) in [row.solo.profile,row.host.profile].into_iter().enumerate(){
            let at=i*2+offset;
            if fingerprints[..at].contains(&profile){return Err("duplicate compiled cross-size/role world fingerprint".into());}
            fingerprints[at]=profile;
        }
    }
    Ok(sizes)
}
fn approval()->Result<(&'static ApprovedProduct,PlanetSizeProfiles),String>{
    let a=APPROVED_PRODUCT.as_ref().ok_or("Normaler Waldplanet-Produktstart noch nicht freigegeben (E265/E271/E250).")?;
    Ok((a,validate_approval(a)?))
}
fn selected_roles(a:&ApprovedProduct,sizes:&PlanetSizeProfiles,size:PlanetSize)->Result<ProductRoleProfiles,String>{
    let row=a.sizes.iter().find(|row|row.size==size).ok_or("selected compiled product size missing")?;
    Ok(ProductRoleProfiles{size:sizes.get(size),seed:row.seed,solo:row.solo,host_guest:row.host})
}
fn planet_dir(size:PlanetSize)->&'static str{
    match size{PlanetSize::Small=>"planet-small",PlanetSize::Medium=>"planet-medium",PlanetSize::Large=>"planet-large"}
}
fn role_slot_name(role:ProductRole,terms:RoleTerms)->Option<String>{
    let stem=match role{ProductRole::Solo=>"solo",ProductRole::Host=>"host",ProductRole::Guest=>return None};
    Some(format!("{stem}.{}",terms.checkpoint_extension))
}
fn invite_name(size:PlanetSize,hex:&str)->String{format!("invite-{}-{hex}.forest-join",size.key())}
fn invite_nonce_name(path:&Path,size:PlanetSize)->bool{
    let prefix=format!("invite-{}-",size.key());
    path.file_name().and_then(|v|v.to_str()).and_then(|v|v.strip_prefix(prefix.as_str())).and_then(|v|v.strip_suffix(".forest-join"))
        .is_some_and(|v|v.len()==32&&v.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f')))
}
fn join_size_path(path:&Path,namespace:&Path,world:&Path,size:PlanetSize)->bool{
    // An explicit externally received invitation may be copied/renamed
    // inside the user profile. The reserved product namespace itself cannot
    // be used to fall back into another size's slot or generated invitation.
    if path.starts_with(namespace){
        return path.parent()==Some(world)&&invite_nonce_name(path,size);
    }
    !PlanetSize::ALL.into_iter().any(|other|other!=size&&invite_nonce_name(path,other))
}
fn reject_development_entry()->Result<(),String>{
    // Refuse the old proof/demo route rather than feed its inherited switches
    // to the normal entry. Product Join/Host choice belongs to the fieldbook.
    if env::args_os().skip(1).next().is_some()||env::vars_os().any(|(key,_)|{
        let key=key.to_string_lossy().to_ascii_uppercase();
        key.starts_with("FOREST_")||key=="BEVY_ASSET_ROOT"||key=="CARGO_MANIFEST_DIR"
    }){return Err("development entry switches are not supported by the normal product".into());}
    Ok(())
}
fn plain(meta:&Metadata)->bool{
    if meta.file_type().is_symlink(){return false;}
    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if meta.file_attributes()&0x400!=0{return false;}}
    true
}
fn clean_absolute(path:&Path)->bool{
    path.is_absolute()&&!path.components().any(|part|matches!(part,Component::ParentDir|Component::CurDir))
}
fn checked_directory(path:&Path)->Result<PathBuf,String>{
    if !clean_absolute(path){return Err("non-absolute/ambiguous product directory".into());}
    for ancestor in path.ancestors().filter(|p|!p.as_os_str().is_empty()){
        let meta=fs::symlink_metadata(ancestor).map_err(|_|"missing product directory")?;
        if !plain(&meta)||!meta.is_dir(){return Err("redirected or non-directory product path".into());}
    }
    fs::canonicalize(path).map_err(|_|"product directory unavailable".into())
}
/// The parent must exist and is checked all the way to its volume root. A
/// redirected/empty/nonregular occupied slot is not a new game, not a backup,
/// and never permission to overwrite it.
fn file_or_absent(path:&Path)->Result<bool,String>{
    if !clean_absolute(path)||checked_directory(path.parent().ok_or("missing file parent")?).is_err(){
        return Err("unavailable or redirected product file parent".into());
    }
    match fs::symlink_metadata(path){
        Ok(m) if plain(&m)&&m.is_file()&&m.len()>0=>Ok(true),
        Err(e) if e.kind()==ErrorKind::NotFound=>Ok(false),
        _=>Err("occupied product path is empty, redirected or nonregular".into()),
    }
}
fn exact_existing_file(path:&Path)->Result<(),String>{
    if !file_or_absent(path)?||!path.canonicalize().is_ok_and(|resolved|resolved==path){
        return Err("missing or redirected product file".into());
    }
    Ok(())
}
fn join_filename(path:&Path)->bool{
    path.extension().and_then(|v|v.to_str())==Some("forest-join")
        &&path.file_name().and_then(|v|v.to_str()).is_some_and(|v|!v.contains(':')&&!v.ends_with('.')&&!v.ends_with(' '))
}
impl ProductPrivateRoot{
    fn check_join_selection(&self,size:PlanetSizeProfile,seed:u64,host_profile:u64)->Result<(),String>{
        if self.size!=size||self.seed!=seed||self.host_profile!=host_profile{
            return Err("private invitation differs from the selected compiled product world".into());
        }
        Ok(())
    }
    fn validate(&self)->Result<(),String>{
        if self.host_profile==0||self.data==self.profile||!self.data.starts_with(&self.profile)
            ||self.world!=self.data.join(planet_dir(self.size.size()))
            ||checked_directory(&self.profile)?!=self.profile||checked_directory(&self.data)?!=self.data
            ||checked_directory(&self.world)?!=self.world{
            return Err("approved private product directory changed".into());
        }
        Ok(())
    }
    fn preference(&self,kind:ProductPreferenceKind)->Result<ProductPreferenceFile,String>{
        let file=ProductPreferenceFile{root:self.clone(),kind,path:self.data.join(kind.filename())};
        // Newly versioned display/control preferences are optional user
        // settings, not save-slot admission. Mint their *exact* approved
        // path from the independently validated root even when the target
        // is malformed/redirected: the actual reader will refuse access and
        // retain safe hardware defaults. Existing language/audio rules stay.
        if kind.settings_v1(){self.validate()?;}else{file.revalidate(kind)?;}
        Ok(file)
    }
    pub(crate) fn preferences(&self)->Result<ProductPreferences,String>{
        Ok(ProductPreferences{language:self.preference(ProductPreferenceKind::Language)?,audio:self.preference(ProductPreferenceKind::Audio)?,
            display:self.preference(ProductPreferenceKind::Display)?,controls:self.preference(ProductPreferenceKind::Controls)?})
    }
    /// No scan, guessed old invitation or token access. An absent random
    /// name is only a target; actual publication still requires create_new.
    pub(crate) fn new_invite_target(&self)->Result<ProductInviteTarget,String>{
        self.validate()?;
        for _ in 0..16{
            let mut nonce=[0u8;16];getrandom::fill(&mut nonce).map_err(|_|"private invite random name unavailable")?;
            let hex=nonce.iter().map(|b|format!("{b:02x}")).collect::<String>();
            let path=self.world.join(invite_name(self.size.size(),&hex));
            match fs::symlink_metadata(&path){
                Err(e) if e.kind()==ErrorKind::NotFound=>{
                    let target=ProductInviteTarget{root:self.clone(),path};target.revalidate()?;return Ok(target);
                }
                Ok(_)=>continue,
                Err(_)=>return Err("private invite target unavailable".into()),
            }
        }
        Err("private invite name limit reached".into())
    }
    /// Accept only a caller's explicit choice, inside the actual Known Folder
    /// profile. Reconstruct the leaf on an independently checked canonical
    /// plain parent; aliases, redirects and alternate streams are rejected.
    pub(crate) fn selected_join_source(&self,path:&Path)->Result<ProductJoinSource,String>{
        self.validate()?;
        if !clean_absolute(path)||!join_filename(path){return Err("explicit private .forest-join file required".into());}
        let parent=checked_directory(path.parent().ok_or("private join file parent missing")?)?;
        if !parent.starts_with(&self.profile){return Err("private join file must remain inside the actual user profile".into());}
        let source=ProductJoinSource{root:self.clone(),path:parent.join(path.file_name().ok_or("private join filename missing")?)};
        source.revalidate()?;Ok(source)
    }
}
impl ProductPreferenceFile{
    pub(crate) fn path(&self)->&Path{&self.path}
    pub(crate) fn revalidate(&self,expected:ProductPreferenceKind)->Result<&Path,String>{
        self.root.validate()?;
        if self.kind!=expected||self.path!=self.root.data.join(expected.filename()){
            return Err("wrong approved product preference kind/path".into());
        }
        if expected.settings_v1(){
            // Corrupt/empty regular settings bytes can fall back to actual
            // local defaults. A redirected/nonregular path is NEVER read or
            // written; unlike historical checkpoints, empty is not fresh.
            match fs::symlink_metadata(&self.path){
                Ok(m) if plain(&m)&&m.is_file()&&self.path.canonicalize().is_ok_and(|p|p==self.path)=>{},
                Err(e) if e.kind()==ErrorKind::NotFound=>{},
                _=>return Err("redirected or nonregular private product settings file".into()),
            }
        }else if file_or_absent(&self.path)?{exact_existing_file(&self.path)?;}
        Ok(&self.path)
    }
}
impl ProductInviteTarget{
    pub(crate) fn profile(&self)->u64{self.root.host_profile}
    pub(crate) fn size_profile(&self)->PlanetSizeProfile{self.root.size}
    pub(crate) fn seed(&self)->u64{self.root.seed}
    pub(crate) fn check_selected_world(&self,size:PlanetSizeProfile,seed:u64,host_profile:u64)->Result<(),String>{
        self.root.check_join_selection(size,seed,host_profile)
    }
    pub(crate) fn revalidate(&self)->Result<&Path,String>{
        self.root.validate()?;
        let valid_name=invite_nonce_name(&self.path,self.root.size.size());
        if self.path.parent()!=Some(self.root.world.as_path())||!valid_name||file_or_absent(&self.path)?{
            return Err("approved private invite requires a fresh exact target".into());
        }
        Ok(&self.path)
    }
}
impl ProductJoinSource{
    pub(crate) fn profile(&self)->u64{self.root.host_profile}
    pub(crate) fn size_profile(&self)->PlanetSizeProfile{self.root.size}
    pub(crate) fn seed(&self)->u64{self.root.seed}
    pub(crate) fn check_selected_world(&self,size:PlanetSizeProfile,seed:u64,host_profile:u64)->Result<(),String>{
        self.root.check_join_selection(size,seed,host_profile)
    }
    pub(crate) fn revalidate(&self)->Result<&Path,String>{
        self.root.validate()?;
        if !join_filename(&self.path)||!self.path.starts_with(&self.root.profile)
            ||!join_size_path(&self.path,&self.root.data,&self.root.world,self.root.size.size()){
            return Err("invalid approved private join source or selected planet size".into());
        }
        exact_existing_file(&self.path)?;
        let meta=fs::symlink_metadata(&self.path).map_err(|_|"private join file unavailable")?;
        self.check_metadata(&meta)?;
        Ok(&self.path)
    }
    pub(crate) fn check_metadata(&self,meta:&Metadata)->Result<(),String>{
        if !plain(meta)||!meta.is_file()||meta.len()==0||meta.len()>MAX_JOIN_BYTES{
            return Err("approved private join file must be regular and bounded".into());
        }
        Ok(())
    }
}
fn exact_file(root:&Path,rel:&str,expected:&[u8])->Result<(),String>{
    let path=root.join(rel);
    if !file_or_absent(&path)?||!path.canonicalize().map_err(|_|"product asset file unavailable")?.starts_with(root){
        return Err(format!("missing or redirected product input: {rel}"));
    }
    let file=File::open(&path).map_err(|_|format!("cannot read product input: {rel}"))?;
    let before=file.metadata().map_err(|_|"product input metadata unavailable")?;
    if !plain(&before)||!before.is_file()||before.len()!=expected.len() as u64{return Err(format!("wrong product input size: {rel}"));}
    let stamp=before.modified().map_err(|_|"product input timestamp unavailable")?;
    let mut actual=Vec::with_capacity(expected.len());
    file.take(expected.len() as u64+1).read_to_end(&mut actual).map_err(|_|"product input read failed")?;
    let after=fs::symlink_metadata(&path).map_err(|_|"product input changed")?;
    if actual!=expected||!plain(&after)||!after.is_file()||after.len()!=before.len()||after.modified().ok()!=Some(stamp){
        return Err(format!("product input differs from compiled cohort: {rel}"));
    }
    Ok(())
}
fn install_roots(a:&ApprovedProduct)->Result<(PathBuf,PathBuf),String>{
    let exe=env::current_exe().map_err(|_|"product executable unavailable")?;
    if exe.file_name().and_then(|n|n.to_str())!=Some("eisplanet.exe")||!file_or_absent(&exe)?{
        return Err("expected the actual installed eisplanet.exe".into());
    }
    let installation=checked_directory(exe.parent().ok_or("missing install parent")?)?;
    // Review packages are explicitly not approved products, even copied or
    // renamed. This marker is only a negative guard, never a proof of release.
    match fs::symlink_metadata(installation.join("candidate-profile.json")){
        Err(e) if e.kind()==ErrorKind::NotFound=>{},
        _=>return Err("review candidate is not the normal product package".into()),
    }
    let asset_root=checked_directory(&installation.join("runtime-assets"))?;
    if asset_root.parent()!=Some(installation.as_path()) {return Err("redirected product asset root".into());}
    exact_file(&asset_root,ASSET_MANIFEST,a.asset_manifest)?;
    exact_file(&asset_root,BALANCING,a.balancing)?;
    Ok((installation,asset_root))
}
/// Only our fixed components may be created. Check each actual directory
/// before/after creation and reject existing symlink/reparse/file. Do not scan
/// the parent, old save paths, candidate slots, or clean any user files.
fn private_roots(folders:PlatformUserFolders,size:PlanetSize)->Result<(PathBuf,PathBuf,PathBuf),String>{
    let profile=checked_directory(&folders.profile)?;
    let local=checked_directory(&folders.local_app_data)?;
    if local==profile||!local.starts_with(&profile){return Err("private product LocalAppData must be inside the actual user profile".into());}
    let mut parent=local;
    for part in DATA_NAMESPACE.into_iter().chain(std::iter::once(planet_dir(size))){
        let path=parent.join(part);
        match fs::symlink_metadata(&path){
            Err(e) if e.kind()==ErrorKind::NotFound=>{
                match fs::create_dir(&path){Ok(())=>{},Err(e) if e.kind()==ErrorKind::AlreadyExists=>{},_=>return Err("private product directory creation failed".into())}
            }
            Ok(m) if plain(&m)&&m.is_dir()=>{},
            _=>return Err("private product directory is redirected or non-directory".into()),
        }
        let resolved=checked_directory(&path)?;
        if resolved.parent()!=Some(parent.as_path()) {return Err("redirected private product directory".into());}
        parent=resolved;
    }
    let namespace=parent.parent().ok_or("missing selected product namespace")?.to_path_buf();
    Ok((profile,namespace,parent))
}
impl ProductStartup{
    /// Nothing has inspected/created filesystem paths or read any launch
    /// environment before the immutable compiled approval. The OS-folder
    /// provider is lazy and never called in the current unapproved source.
    /// No default or secondary game is registered here.
    pub(crate) fn prepare()->Result<Self,String>{Self::prepare_for_size(PlanetSize::Medium)}
    /// Future trusted in-product menu selection. Never parse candidate flags,
    /// process environment, arbitrary radius or a user-supplied fingerprint.
    pub(crate) fn prepare_for_size(size:PlanetSize)->Result<Self,String>{
        let (approved,sizes)=approval()?;
        let roles=selected_roles(approved,&sizes,size)?;
        reject_development_entry()?;
        let (installation,asset_root)=install_roots(approved)?;
        let (user_profile,data_root,world_root)=private_roots(product_platform_folders::current_user()?,size)?;
        Ok(Self{installation,asset_root,user_profile,data_root,world_root,approved,sizes,roles})
    }
    pub(crate) fn size_profile(&self)->PlanetSizeProfile{self.roles.size_profile()}
    pub(crate) fn seed(&self)->u64{self.roles.seed()}
    pub(crate) fn size_profiles(&self)->&PlanetSizeProfiles{&self.sizes}
    pub(crate) fn installation(&self)->&Path{&self.installation}
    pub(crate) fn asset_root(&self)->&Path{&self.asset_root}
    pub(crate) fn asset_inputs(&self)->ProductAssetInputs<'_>{
        ProductAssetInputs{root:&self.asset_root,tree_tag:self.roles.solo.capabilities.tree_tag}
    }
    pub(crate) fn user_profile(&self)->&Path{&self.user_profile}
    /// One stable private world root for the selected size. Preferences
    /// stay shared across sizes via the typed preferences() accessor. No
    /// invitation creation, discovery or token read here.
    pub(crate) fn private_data_root(&self)->&Path{&self.world_root}
    pub(crate) fn source_commit(&self)->&str{self.approved.source_commit}
    pub(crate) fn role_profiles(&self)->ProductRoleProfiles{
        self.roles
    }
    /// The actual normal owner/handshake must prove these values using the
    /// existing real frozen profile and verified original model banks. This
    /// compatibility check is not an owner constructor or a trust token.
    pub(crate) fn check_actual_role(&self,role:ProductRole,actual:ActualProductIdentity<'_>)->Result<(),String>{
        self.role_profiles().check_actual_role(role,actual)
    }
    pub(crate) fn slot(&self,role:ProductRole)->Result<ProductSlot,String>{
        let Some(filename)=role_slot_name(role,self.roles.terms(role)) else{return Ok(ProductSlot::GuestOnly)};
        self.private_root().validate()?;
        let path=self.world_root.join(filename);
        // Presence is not decoded content/profile verification. Actual typed
        // loader before Continue and actual create-new writer before Fresh.
        Ok(if file_or_absent(&path)?{ProductSlot::Continue(path)}else{ProductSlot::Fresh(path)})
    }
    pub(crate) fn private_root(&self)->ProductPrivateRoot{
        ProductPrivateRoot{profile:self.user_profile.clone(),data:self.data_root.clone(),world:self.world_root.clone(),
            size:self.roles.size,seed:self.roles.seed,host_profile:self.roles.host_guest.profile}
    }
    pub(crate) fn preferences(&self)->Result<ProductPreferences,String>{self.private_root().preferences()}
}

#[cfg(test)]
mod tests{
    use super::*;
    // Synthetic identity numbers exist only for tests of the cohort guards.
    // They do not prove any actual owner, peer, native role or product.
    fn synthetic_cohort()->ApprovedProduct{
        let caps=ProductCapabilities{tree_tag:101,fleet_tag:Some(102),robot_track_terms:Some(b"test-tracks"),
            generator_terms:Some(b"test-generator"),configured_heat:true,station:true,industry:true,storage_power:true,
            jetpack:true,research:true,progress_stats:true,world_time:true};
        let row=|size,seed,solo,host|ApprovedSizeRoles{size,seed,
            solo:RoleTerms{profile:solo,checkpoint_extension:COMPACT_EXTENDED_CHECKPOINT_EXTENSION,capabilities:caps},
            host:RoleTerms{profile:host,checkpoint_extension:COMPACT_EXTENDED_HOST_HD_COMBINED_GENERATOR_V19_CHECKPOINT_EXTENSION,capabilities:caps}};
        ApprovedProduct{source_commit:"0123456789abcdef0123456789abcdef01234567",asset_manifest:b"test-only manifest",
            balancing:include_bytes!("../../assets/balancing.toml"),sizes:[
                row(PlanetSize::Small,42,1,2),row(PlanetSize::Medium,42,3,4),row(PlanetSize::Large,42,5,6),
            ]}
    }
    #[test]
    fn product_approval_remains_absent_for_every_size(){
        assert_eq!(PlanetSize::default(),PlanetSize::Medium);
        assert!(APPROVED_PRODUCT.is_none());
        for size in PlanetSize::ALL{
            let error=ProductStartup::prepare_for_size(size).err().unwrap();
            assert!(error.contains("noch nicht freigegeben"));
        }
    }
    #[test]
    fn cohort_selects_exact_world_size_and_role_and_rejects_reuse(){
        let a=synthetic_cohort();
        let sizes=validate_approval(&a).unwrap();
        for (i,size) in PlanetSize::ALL.into_iter().enumerate(){
            let role=selected_roles(&a,&sizes,size).unwrap();
            let solo=a.sizes[i].solo;
            let host=a.sizes[i].host;
            assert_eq!(role.size_profile(),sizes.get(size));
            assert_eq!(role.seed(),42);
            role.check_world_selection(sizes.get(size),42).unwrap();
            assert!(role.check_world_selection(sizes.get(size),43).is_err());
            role.check_actual_role(ProductRole::Solo,ActualProductIdentity{profile:solo.profile,capabilities:solo.capabilities}).unwrap();
            for which in [ProductRole::Host,ProductRole::Guest]{
                role.check_actual_role(which,ActualProductIdentity{profile:host.profile,capabilities:host.capabilities}).unwrap();
                assert!(role.check_actual_role(which,ActualProductIdentity{profile:solo.profile,capabilities:solo.capabilities}).is_err());
            }
            assert!(role.check_owner_codec(ProductRole::Guest,host.checkpoint_extension).is_err());
            let other=a.sizes[(i+1)%3].host;
            assert!(role.check_world_selection(sizes.get(a.sizes[(i+1)%3].size),42).is_err());
            assert!(role.check_actual_role(ProductRole::Guest,ActualProductIdentity{profile:other.profile,capabilities:other.capabilities}).is_err());
        }
        let mut bad=synthetic_cohort();
        bad.sizes[2].host.profile=bad.sizes[1].host.profile;assert!(validate_approval(&bad).is_err());
        let mut bad=synthetic_cohort();
        bad.sizes.swap(0,1);assert!(validate_approval(&bad).is_err());
        let mut bad=synthetic_cohort();
        bad.sizes[1].solo.profile=0;assert!(validate_approval(&bad).is_err());
        let mut bad=synthetic_cohort();
        bad.sizes[1].host.checkpoint_extension=COMPACT_EXTENDED_CHECKPOINT_EXTENSION;assert!(validate_approval(&bad).is_err());
        let mut bad=synthetic_cohort();
        bad.sizes[1].host.checkpoint_extension="forest-globe-compact-extended-host-hd-combined-v17-checkpoint";
        assert!(validate_approval(&bad).is_err());
        let mut bad=synthetic_cohort();
        bad.sizes[1].host.capabilities.tree_tag=999;assert!(validate_approval(&bad).is_err());
        let mut bad=synthetic_cohort();
        bad.balancing=b"";assert!(validate_approval(&bad).is_err());
    }
    #[test]
    fn size_names_isolate_role_slots_and_generated_private_invites(){
        let a=synthetic_cohort();let sizes=validate_approval(&a).unwrap();
        let namespace=Path::new("ProductData-v2");let nonce="0123456789abcdef0123456789abcdef";
        let mut paths=Vec::new();
        for size in PlanetSize::ALL{
            let roles=selected_roles(&a,&sizes,size).unwrap();
            let world=namespace.join(planet_dir(size));
            for role in [ProductRole::Solo,ProductRole::Host]{
                let path=world.join(role_slot_name(role,roles.terms(role)).unwrap());
                assert!(!paths.contains(&path));paths.push(path);
            }
            assert!(role_slot_name(ProductRole::Guest,roles.terms(ProductRole::Guest)).is_none());
            let own=world.join(invite_name(size,nonce));
            assert!(join_filename(&own)&&join_size_path(&own,namespace,&world,size));
            assert!(!join_size_path(&namespace.join(invite_name(size,nonce)),namespace,&world,size));
            assert!(!invite_nonce_name(&world.join(invite_name(size,"bad")),size));
            let copied=Path::new("incoming").join("chosen.forest-join");
            assert!(join_size_path(&copied,namespace,&world,size));
            for other in PlanetSize::ALL.into_iter().filter(|v|*v!=size){
                let wrong=namespace.join(planet_dir(other)).join(invite_name(other,nonce));
                assert!(!join_size_path(&wrong,namespace,&world,size));
                assert!(!join_size_path(&Path::new("incoming").join(invite_name(other,nonce)),namespace,&world,size));
            }
        }
        assert_eq!(paths.len(),6);
    }
}
