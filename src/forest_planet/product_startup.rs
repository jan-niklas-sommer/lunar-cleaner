//! E265/E271 isolated normal product bootstrap policy and typed private-path
//! prerequisites. No registered/active product start: the complete same-world
//! HD Solo/Host/Guest and real acceptance still do not exist. No environment/
//! descriptor can opt in.
use std::{env,fs::{self,File,Metadata},io::{ErrorKind,Read},path::{Component,Path,PathBuf}};
#[path="product_platform_folders.rs"]
mod product_platform_folders;

const DATA_NAMESPACE:[&str;3]=["Eisplanet","ForestSurfaceV1","ProductData-v1"];
const ASSET_MANIFEST:&str="forest/asset-manifest.json";
const BALANCING:&str="balancing.toml";
const MAX_MANIFEST_BYTES:usize=4*1024*1024;
const MAX_BALANCING_BYTES:usize=1024*1024;
const MAX_TRACK_TERMS_BYTES:usize=16*1024;
const MAX_GENERATOR_TERMS_BYTES:usize=1024;
const MAX_JOIN_BYTES:u64=512;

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
pub(crate) struct ProductRoleProfiles{solo:RoleTerms,host_guest:RoleTerms}
impl ProductRoleProfiles{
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
    solo:RoleTerms,host:RoleTerms,
}
// Deliberately absent: the distinct compact normal HD V7 generator Solo and
// V17 combined Host/Guest review profiles still lack identical actual
// generator and dynamic/native proof. Do not fill
// this from a candidate descriptor, a historical test or an env command.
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
    installation:PathBuf,asset_root:PathBuf,user_profile:PathBuf,data_root:PathBuf,
    approved:&'static ApprovedProduct,
}
#[derive(Debug,PartialEq,Eq)]
pub(crate) enum ProductSlot{Fresh(PathBuf),Continue(PathBuf),GuestOnly}
/// Only the already approved ProductStartup can mint this private root. It
/// owns no session, preference state, invite token or read/write operation.
#[derive(Clone)]
pub(crate) struct ProductPrivateRoot{profile:PathBuf,data:PathBuf,host_profile:u64}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum ProductPreferenceKind{Language,Audio}
impl ProductPreferenceKind{
    fn filename(self)->&'static str{match self{Self::Language=>"language.forest-language",Self::Audio=>"audio.forest-audio"}}
}
#[derive(Clone)]
pub(crate) struct ProductPreferenceFile{root:ProductPrivateRoot,kind:ProductPreferenceKind,path:PathBuf}
pub(crate) struct ProductPreferences{pub language:ProductPreferenceFile,pub audio:ProductPreferenceFile}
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
fn approval()->Result<&'static ApprovedProduct,String>{
    let a=APPROVED_PRODUCT.as_ref().ok_or("Normaler Waldplanet-Produktstart noch nicht freigegeben (E265/E271/E250).")?;
    if !lowercase_hex_commit(a.source_commit)||a.solo.profile==0||a.host.profile==0
        ||a.solo.profile==a.host.profile||a.solo.checkpoint_extension==a.host.checkpoint_extension
        ||!a.solo.capabilities.complete()||!a.host.capabilities.complete()||a.solo.capabilities!=a.host.capabilities
        ||!forest_checkpoint_extension(a.solo.checkpoint_extension)||!forest_checkpoint_extension(a.host.checkpoint_extension)
        ||a.asset_manifest.is_empty()||a.asset_manifest.len()>MAX_MANIFEST_BYTES
        ||a.balancing.is_empty()||a.balancing.len()>MAX_BALANCING_BYTES{return Err("invalid compiled product cohort".into());}
    Ok(a)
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
    fn validate(&self)->Result<(),String>{
        if self.host_profile==0||self.data==self.profile||!self.data.starts_with(&self.profile)
            ||checked_directory(&self.profile)?!=self.profile||checked_directory(&self.data)?!=self.data{
            return Err("approved private product directory changed".into());
        }
        Ok(())
    }
    fn preference(&self,kind:ProductPreferenceKind)->Result<ProductPreferenceFile,String>{
        let file=ProductPreferenceFile{root:self.clone(),kind,path:self.data.join(kind.filename())};
        file.revalidate(kind)?;Ok(file)
    }
    pub(crate) fn preferences(&self)->Result<ProductPreferences,String>{
        Ok(ProductPreferences{language:self.preference(ProductPreferenceKind::Language)?,audio:self.preference(ProductPreferenceKind::Audio)?})
    }
    /// No scan, guessed old invitation or token access. An absent random
    /// name is only a target; actual publication still requires create_new.
    pub(crate) fn new_invite_target(&self)->Result<ProductInviteTarget,String>{
        self.validate()?;
        for _ in 0..16{
            let mut nonce=[0u8;16];getrandom::fill(&mut nonce).map_err(|_|"private invite random name unavailable")?;
            let hex=nonce.iter().map(|b|format!("{b:02x}")).collect::<String>();
            let path=self.data.join(format!("invite-{hex}.forest-join"));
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
        if file_or_absent(&self.path)?{exact_existing_file(&self.path)?;}
        Ok(&self.path)
    }
}
impl ProductInviteTarget{
    pub(crate) fn profile(&self)->u64{self.root.host_profile}
    pub(crate) fn revalidate(&self)->Result<&Path,String>{
        self.root.validate()?;
        let valid_name=self.path.file_name().and_then(|v|v.to_str()).and_then(|v|v.strip_prefix("invite-")).and_then(|v|v.strip_suffix(".forest-join"))
            .is_some_and(|v|v.len()==32&&v.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f')));
        if self.path.parent()!=Some(self.root.data.as_path())||!valid_name||file_or_absent(&self.path)?{
            return Err("approved private invite requires a fresh exact target".into());
        }
        Ok(&self.path)
    }
}
impl ProductJoinSource{
    pub(crate) fn profile(&self)->u64{self.root.host_profile}
    pub(crate) fn revalidate(&self)->Result<&Path,String>{
        self.root.validate()?;
        if !join_filename(&self.path)||!self.path.starts_with(&self.root.profile){return Err("invalid approved private join source".into());}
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
fn private_roots(folders:PlatformUserFolders)->Result<(PathBuf,PathBuf),String>{
    let profile=checked_directory(&folders.profile)?;
    let local=checked_directory(&folders.local_app_data)?;
    if local==profile||!local.starts_with(&profile){return Err("private product LocalAppData must be inside the actual user profile".into());}
    let mut parent=local;
    for part in DATA_NAMESPACE{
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
    Ok((profile,parent))
}
impl ProductStartup{
    /// Nothing has inspected/created filesystem paths or read any launch
    /// environment before the immutable compiled approval. The OS-folder
    /// provider is lazy and never called in the current unapproved source.
    /// No default or secondary game is registered here.
    pub(crate) fn prepare()->Result<Self,String>{
        let approved=approval()?;
        reject_development_entry()?;
        let (installation,asset_root)=install_roots(approved)?;
        let (user_profile,data_root)=private_roots(product_platform_folders::current_user()?)?;
        Ok(Self{installation,asset_root,user_profile,data_root,approved})
    }
    pub(crate) fn installation(&self)->&Path{&self.installation}
    pub(crate) fn asset_root(&self)->&Path{&self.asset_root}
    pub(crate) fn asset_inputs(&self)->ProductAssetInputs<'_>{
        ProductAssetInputs{root:&self.asset_root,tree_tag:self.approved.solo.capabilities.tree_tag}
    }
    pub(crate) fn user_profile(&self)->&Path{&self.user_profile}
    /// Existing future Host invite and preference owners may use this one
    /// private root. No invitation creation, discovery or token read here.
    pub(crate) fn private_data_root(&self)->&Path{&self.data_root}
    pub(crate) fn source_commit(&self)->&str{self.approved.source_commit}
    pub(crate) fn role_profiles(&self)->ProductRoleProfiles{
        ProductRoleProfiles{solo:self.approved.solo,host_guest:self.approved.host}
    }
    /// The actual normal owner/handshake must prove these values using the
    /// existing real frozen profile and verified original model banks. This
    /// compatibility check is not an owner constructor or a trust token.
    pub(crate) fn check_actual_role(&self,role:ProductRole,actual:ActualProductIdentity<'_>)->Result<(),String>{
        self.role_profiles().check_actual_role(role,actual)
    }
    pub(crate) fn slot(&self,role:ProductRole)->Result<ProductSlot,String>{
        let (stem,terms)=match role{ProductRole::Solo=>("solo",self.approved.solo),ProductRole::Host=>("host",self.approved.host),
            ProductRole::Guest=>return Ok(ProductSlot::GuestOnly)};
        self.private_root().validate()?;
        let path=self.data_root.join(format!("{stem}.{}",terms.checkpoint_extension));
        // Presence is not decoded content/profile verification. Actual typed
        // loader before Continue and actual create-new writer before Fresh.
        Ok(if file_or_absent(&path)?{ProductSlot::Continue(path)}else{ProductSlot::Fresh(path)})
    }
    pub(crate) fn private_root(&self)->ProductPrivateRoot{
        ProductPrivateRoot{profile:self.user_profile.clone(),data:self.data_root.clone(),host_profile:self.approved.host.profile}
    }
    pub(crate) fn preferences(&self)->Result<ProductPreferences,String>{self.private_root().preferences()}
}
