//! E293 private local settings persistence. No second display/control owner,
//! no gameplay/save migration, no preference discovery or path inference.
//! Every write takes the actual confirmed typed snapshot from the native
//! caller, validates/encodes it, then publishes and reads back one exact file.
use super::{NativePreferencePath,private_join_path};
use crate::{cozy_menu::{ForestGraphicsLevel,display_contract::DisplaySettings},product_startup::{ProductPreferenceFile,ProductPreferenceKind}};
use bevy::prelude::Resource;
use serde::{Deserialize,Serialize};
use std::{ffi::OsStr,fs::{self,File,Metadata,OpenOptions},io::{ErrorKind,Read,Write},marker::PhantomData,path::{Component,Path,PathBuf}};

pub(super) trait SettingsPreference:Sized+Send+Sync+'static{
    const KIND:ProductPreferenceKind;
    fn encode_body(&self)->Result<String,String>;
    fn decode_body(text:&str)->Result<Self,String>;
}
/// Disk DTO only: absent sections mean not confirmed, NOT a guessed mode or
/// disabled effect. Native owners retain the last real accepted section while
/// another is unavailable/pending. An empty whole envelope is not persisted.
#[derive(Clone,Debug,Default,PartialEq,Eq)]
pub(super) struct SavedDisplayPreferences{
    pub display:Option<DisplaySettings>,
    pub graphics:Option<SavedGraphicsPreferences>,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct SavedGraphicsPreferences{
    pub level:ForestGraphicsLevel,pub shadows:bool,pub distance_fog:bool,pub bloom:bool,pub ssao:Option<bool>,
}
#[derive(Clone,Copy,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
enum DiskGraphicsLevel{Low,Balanced,High}
impl From<ForestGraphicsLevel> for DiskGraphicsLevel{
    fn from(v:ForestGraphicsLevel)->Self{match v{ForestGraphicsLevel::Low=>Self::Low,ForestGraphicsLevel::Balanced=>Self::Balanced,ForestGraphicsLevel::High=>Self::High}}
}
impl From<DiskGraphicsLevel> for ForestGraphicsLevel{
    fn from(v:DiskGraphicsLevel)->Self{match v{DiskGraphicsLevel::Low=>Self::Low,DiskGraphicsLevel::Balanced=>Self::Balanced,DiskGraphicsLevel::High=>Self::High}}
}
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct DiskGraphics{level:DiskGraphicsLevel,shadows:bool,distance_fog:bool,bloom:bool,ssao:Option<bool>}
impl From<SavedGraphicsPreferences> for DiskGraphics{
    fn from(v:SavedGraphicsPreferences)->Self{Self{level:v.level.into(),shadows:v.shadows,distance_fog:v.distance_fog,bloom:v.bloom,ssao:v.ssao}}
}
impl From<DiskGraphics> for SavedGraphicsPreferences{
    fn from(v:DiskGraphics)->Self{Self{level:v.level.into(),shadows:v.shadows,distance_fog:v.distance_fog,bloom:v.bloom,ssao:v.ssao}}
}
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct DiskDisplay{version:u8,display:Option<DisplaySettings>,graphics:Option<DiskGraphics>}
impl SavedGraphicsPreferences{
    fn validate(self)->bool{
        // These are actual installed readbacks, not latent wishes. Existing
        // configure_camera excludes Bloom under Low, and native detail
        // activation rejects enabling it there. The native SSAO read yields
        // Some only for a verified High capability; other presets are None.
        (self.level!=ForestGraphicsLevel::Low||!self.bloom)
            &&(self.level==ForestGraphicsLevel::High||self.ssao.is_none())
    }
}
impl SavedDisplayPreferences{
    fn validate(&self)->bool{
        (self.display.is_some()||self.graphics.is_some())&&self.display.as_ref().is_none_or(DisplaySettings::validate)
            &&self.graphics.is_none_or(SavedGraphicsPreferences::validate)
    }
}
impl SettingsPreference for SavedDisplayPreferences{
    const KIND:ProductPreferenceKind=ProductPreferenceKind::Display;
    fn encode_body(&self)->Result<String,String>{
        if !self.validate(){return Err("invalid confirmed display/graphics settings".into());}
        toml::to_string(&DiskDisplay{version:1,display:self.display.clone(),graphics:self.graphics.map(Into::into)})
            .map_err(|_|"could not encode confirmed display/graphics settings".into())
    }
    fn decode_body(text:&str)->Result<Self,String>{
        let disk:DiskDisplay=toml::from_str(text).map_err(|_|"invalid display/graphics settings".to_owned())?;
        let result=Self{display:disk.display,graphics:disk.graphics.map(Into::into)};
        if disk.version!=1||!result.validate(){return Err("invalid display/graphics settings schema".into());}
        Ok(result)
    }
}
impl SettingsPreference for crate::control_settings::ControlSettings{
    const KIND:ProductPreferenceKind=ProductPreferenceKind::Controls;
    fn encode_body(&self)->Result<String,String>{self.to_toml()}
    fn decode_body(text:&str)->Result<Self,String>{Self::from_toml(text)}
}

fn specification(kind:ProductPreferenceKind)->Result<(&'static str,&'static [u8],usize,fn(&OsStr)->Result<PathBuf,String>),String>{
    match kind{
        ProductPreferenceKind::Display=>Ok(("FOREST_BOOK_DISPLAY_FILE",b"FOREST_LOCAL_DISPLAY_V1\n",4096,candidate_display)),
        ProductPreferenceKind::Controls=>Ok(("FOREST_BOOK_CONTROLS_FILE",b"FOREST_LOCAL_CONTROLS_V1\n",32768,candidate_controls)),
        _=>Err("wrong private native settings marker kind".into()),
    }
}
fn candidate_display(value:&OsStr)->Result<PathBuf,String>{candidate_path(value,ProductPreferenceKind::Display)}
fn candidate_controls(value:&OsStr)->Result<PathBuf,String>{candidate_path(value,ProductPreferenceKind::Controls)}
fn plain(meta:&Metadata)->bool{
    if meta.file_type().is_symlink(){return false;}
    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if meta.file_attributes()&0x400!=0{return false;}}
    true
}
fn candidate_path(value:&OsStr,kind:ProductPreferenceKind)->Result<PathBuf,String>{
    let input=Path::new(value);
    if !input.is_absolute()||input.components().any(|c|matches!(c,Component::CurDir|Component::ParentDir))
        ||input.file_name()!=Some(OsStr::new(kind.filename())){return Err("wrong exact private native settings filename".into());}
    let parent=input.parent().ok_or("private native settings parent missing")?;
    for component in parent.ancestors().filter(|p|!p.as_os_str().is_empty()){
        if !fs::symlink_metadata(component).is_ok_and(|m|plain(&m)&&m.is_dir()){
            return Err("unavailable or redirected private native settings parent".into());
        }
    }
    // Candidate only: same explicitly selected current-user-home resolver as
    // the existing private language/audio paths. Product never takes it.
    private_join_path(input).map_err(|_|"private native settings must remain in an existing user-home directory".into())
}
fn matching_metadata(a:&Metadata,b:&Metadata)->bool{
    if !plain(a)||!plain(b)||!a.is_file()||!b.is_file()||a.len()!=b.len()||a.modified().ok()!=b.modified().ok(){return false;}
    #[cfg(unix)] {use std::os::unix::fs::MetadataExt;if a.dev()!=b.dev()||a.ino()!=b.ino(){return false;}}
    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if a.creation_time()!=b.creation_time()||a.file_attributes()!=b.file_attributes(){return false;}}
    true
}
fn read_raw(path:&Path,max:usize)->Result<Option<Vec<u8>>,String>{
    let prior=match fs::symlink_metadata(path){
        Ok(m)=>m,Err(e) if e.kind()==ErrorKind::NotFound=>return Ok(None),
        Err(_)=>return Err("private settings metadata unavailable".into()),
    };
    if !plain(&prior)||!prior.is_file()||prior.len()>max as u64||path.canonicalize().ok().as_deref()!=Some(path){
        return Err("private settings file oversized, nonregular or redirected".into());
    }
    let mut options=OpenOptions::new();options.read(true);
    #[cfg(windows)] {use std::os::windows::fs::OpenOptionsExt;options.custom_flags(0x0020_0000);}
    let mut file=options.open(path).map_err(|_|"private settings file cannot be opened")?;
    let opened=file.metadata().map_err(|_|"private settings read metadata missing")?;
    if !matching_metadata(&prior,&opened){return Err("private settings changed before read".into());}
    let mut bytes=Vec::with_capacity(opened.len() as usize);
    (&mut file).take(max as u64+1).read_to_end(&mut bytes).map_err(|_|"private settings read failed")?;
    let closed=file.metadata().map_err(|_|"private settings read metadata unavailable")?;
    let path_after=fs::symlink_metadata(path).map_err(|_|"private settings path changed during read")?;
    if bytes.len()>max||bytes.len() as u64!=opened.len()||!matching_metadata(&opened,&closed)
        ||!matching_metadata(&opened,&path_after)||path.canonicalize().ok().as_deref()!=Some(path){
        return Err("private settings changed during read".into());
    }
    Ok(Some(bytes))
}
fn decode<T:SettingsPreference>(bytes:&[u8])->Result<T,String>{
    let (_,magic,limit,_)=specification(T::KIND)?;
    if bytes.len()>limit{return Err("private settings marker exceeds cap".into());}
    let body=bytes.strip_prefix(magic).ok_or("unknown private settings marker version")?;
    let body=std::str::from_utf8(body).map_err(|_|"invalid private settings text encoding")?;
    T::decode_body(body)
}
fn encode<T:SettingsPreference>(value:&T)->Result<Vec<u8>,String>{
    let (_,magic,limit,_)=specification(T::KIND)?;
    let body=value.encode_body()?;
    if body.len().checked_add(magic.len()).is_none_or(|n|n>limit){return Err("private confirmed settings exceed cap".into());}
    let mut bytes=Vec::with_capacity(magic.len()+body.len());bytes.extend(magic);bytes.extend(body.as_bytes());
    // Ensure the same strict selected decoder can read the wanted snapshot.
    let verified=decode::<T>(&bytes)?;
    if verified.encode_body()?!=body{return Err("private settings typed roundtrip differs".into());}
    Ok(bytes)
}
/// Only empty or recognizably owned damaged V1 content may be repaired
/// after explicit Apply. A parsed future body version is preserved even if
/// its surrounding outer marker was mislabeled as V1.
fn repairable_owned_marker(bytes:&[u8],magic:&[u8])->bool{
    if bytes.is_empty(){return true;}
    let Some(body)=bytes.strip_prefix(magic)else{return false;};
    let Ok(text)=std::str::from_utf8(body)else{return true;};
    match toml::from_str::<toml::Value>(text){
        Ok(value)=>value.get("version").is_none_or(|v|v.as_integer()==Some(1)),
        Err(_)=>true, // malformed syntax under the exact known outer marker
    }
}
/// A typed disk lease, not an actual setting or input/display controller.
/// Keeping it across applies detects another writer's changed exact bytes.
#[derive(Resource)]
pub(super) struct SettingsStore<T:SettingsPreference>{
    path:Option<NativePreferencePath>,expected:Option<Vec<u8>>,blocked:bool,_snapshot:PhantomData<T>,
}
impl<T:SettingsPreference> SettingsStore<T>{
    fn disabled()->Self{Self{path:None,expected:None,blocked:true,_snapshot:PhantomData}}
    fn load(selection:Result<Option<NativePreferencePath>,String>)->Result<(Option<T>,Self,Option<String>),String>{
        let (_,magic,limit,check)=specification(T::KIND)?;
        let path=match selection{
            Ok(v)=>v,
            Err(_)=>return Ok((None,Self::disabled(),Some("Private settings path unavailable; actual local defaults used; file preserved.".into()))),
        };
        let mut store=Self{path,expected:None,blocked:false,_snapshot:PhantomData};
        let Some(selection)=&store.path else{return Ok((None,store,None));};
        let found=(||{
            let path=selection.revalidate(T::KIND,check)?;
            if path!=selection.path(){return Err("private settings owner path changed".to_owned());}
            let raw=read_raw(&path,limit)?;
            if selection.revalidate(T::KIND,check)?!=path{return Err("private settings path changed during read".into());}
            Ok(raw)
        })();
        let raw=match found{
            Ok(v)=>v,
            Err(_)=>{store.blocked=true;return Ok((None,store,Some("Private settings file unavailable or unsafe; actual local defaults used; file preserved.".into())));}
        };
        let Some(bytes)=raw else{return Ok((None,store,None));};
        match decode::<T>(&bytes){
            Ok(value)=>{store.expected=Some(bytes);Ok((Some(value),store,None))}
            Err(_)=>{
                // Known damaged V1/empty exact file may be repaired ONLY by
                // a later explicit confirmed apply; no startup overwrite.
                // Future/foreign format is never assumed to be ours.
                store.blocked=!repairable_owned_marker(&bytes,magic);
                store.expected=Some(bytes);
                let warning=if store.blocked{"Unsupported private settings version; actual local defaults used; file preserved."}
                    else{"Damaged private settings; actual local defaults used. A later confirmed apply may repair the file."};
                Ok((None,store,Some(warning.into())))
            }
        }
    }
    pub(super) fn load_candidate()->Result<(Option<T>,Self,Option<String>),String>{
        let (key,_,_,check)=specification(T::KIND)?;
        Self::load(std::env::var_os(key).map(|p|check(&p).map(NativePreferencePath::Candidate)).transpose())
    }
    pub(super) fn load_product(file:ProductPreferenceFile)->Result<(Option<T>,Self,Option<String>),String>{
        Self::load(Ok(Some(NativePreferencePath::Product(file))))
    }
    /// Call only after native accepted/confirmed apply, never for a pending
    /// display request, a hover, a guessed default or a failed device read.
    pub(super) fn persist(&mut self,confirmed:&T)->Result<(),String>{
        let wanted=encode(confirmed)?;
        if self.blocked{return Err("private settings file preserved; correct the private file and restart before saving".into());}
        let Some(selection)=&self.path else{return Ok(());};
        let (_,_,limit,check)=specification(T::KIND)?;
        publish(selection,T::KIND,check,limit,self.expected.as_deref(),&wanted)?;
        self.expected=Some(wanted);Ok(())
    }
}
fn create_pending(path:&Path)->Result<(PathBuf,File),String>{
    let parent=path.parent().ok_or("private settings parent missing")?;
    for _ in 0..16{
        let mut nonce=[0u8;16];getrandom::fill(&mut nonce).map_err(|_|"private settings nonce unavailable")?;
        let nonce=nonce.iter().map(|b|format!("{b:02x}")).collect::<String>();
        let pending=parent.join(format!(".forest-settings-{nonce}.pending"));
        let mut options=OpenOptions::new();options.write(true).create_new(true);
        #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;options.mode(0o600);}
        match options.open(&pending){
            Ok(file)=>return Ok((pending,file)),Err(e) if e.kind()==ErrorKind::AlreadyExists=>{},
            Err(_)=>return Err("private settings pending file cannot be created".into()),
        }
    }
    Err("private settings pending name limit".into())
}
fn publish(selection:&NativePreferencePath,kind:ProductPreferenceKind,check:fn(&OsStr)->Result<PathBuf,String>,limit:usize,
    expected:Option<&[u8]>,wanted:&[u8])->Result<(),String>{
    let path=selection.revalidate(kind,check)?;
    if path!=selection.path()||read_raw(&path,limit)?.as_deref()!=expected{
        return Err("private settings changed since read; existing file preserved".into());
    }
    if expected==Some(wanted){return Ok(());}
    let (pending,mut file)=create_pending(&path)?;
    let written=file.write_all(wanted).and_then(|_|file.sync_all()).map_err(|_|"private settings write/sync failed".to_owned());
    let stamp=file.metadata().ok();drop(file);
    let owns_pending=||stamp.as_ref().is_some_and(|stamp|fs::symlink_metadata(&pending).is_ok_and(|m|matching_metadata(stamp,&m))
        &&pending.canonicalize().ok().as_deref()==Some(pending.as_path()));
    let mut moved=false;
    let result=written.and_then(|_|{
        if !owns_pending()||read_raw(&pending,limit)?.as_deref()!=Some(wanted)
            ||selection.revalidate(kind,check)?!=path||read_raw(&path,limit)?.as_deref()!=expected{
            return Err("private settings changed before publication; existing file preserved".into());
        }
        if expected.is_none(){
            // Atomic create without replacing an independently appeared file.
            fs::hard_link(&pending,&path).map_err(|_|"private settings fresh publication failed".to_owned())?;
        }else{
            // Same-directory atomic replacement after the exact old owned
            // marker check, so a failed write cannot truncate the old file.
            fs::rename(&pending,&path).map_err(|_|"private settings atomic replacement failed".to_owned())?;moved=true;
        }
        if selection.revalidate(kind,check)?!=path||read_raw(&path,limit)?.as_deref()!=Some(wanted){
            return Err("private settings publication readback differs".into());
        }
        #[cfg(unix)] {
            File::open(path.parent().ok_or("private settings parent missing")?)
                .and_then(|parent|parent.sync_all()).map_err(|_|"private settings directory sync failed")?;
        }
        Ok(())
    });
    // Never delete target/other files and never remove a replaced temp path.
    if !moved&&owns_pending(){let _=fs::remove_file(&pending);}
    result
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::cozy_menu::display_contract::{DisplayMode,SyncMode,FrameCap};
    fn display()->DisplaySettings{DisplaySettings{mode:DisplayMode::Windowed,width:1280,height:720,refresh_millihertz:None,bit_depth:None,
        monitor_index:0,monitor_key:"monitor-0".into(),sync:SyncMode::Vsync,frame_cap:FrameCap::Fps60}}
    #[test]
    fn display_and_graphics_are_independent_exact_typed_sections(){
        let graphics=SavedGraphicsPreferences{level:ForestGraphicsLevel::Low,shadows:false,distance_fog:true,bloom:false,ssao:None};
        for value in [SavedDisplayPreferences{display:Some(display()),graphics:Some(graphics)},
            SavedDisplayPreferences{display:Some(display()),graphics:None},SavedDisplayPreferences{display:None,graphics:Some(graphics)}]{
            assert_eq!(decode::<SavedDisplayPreferences>(&encode(&value).unwrap()).unwrap(),value);
        }
        assert!(encode(&SavedDisplayPreferences::default()).is_err());
        let invalid_low=SavedGraphicsPreferences{bloom:true,..graphics};
        assert!(encode(&SavedDisplayPreferences{display:None,graphics:Some(invalid_low)}).is_err());
        let invalid_ssao=SavedGraphicsPreferences{level:ForestGraphicsLevel::Balanced,ssao:Some(false),..graphics};
        assert!(encode(&SavedDisplayPreferences{display:None,graphics:Some(invalid_ssao)}).is_err());
        // Custom detail toggles remain valid for genuine Low/Balanced/High
        // choices; no preset forcibly replaces user shadows/fog selection.
        let custom=SavedGraphicsPreferences{level:ForestGraphicsLevel::High,ssao:Some(false),bloom:false,shadows:false,distance_fog:false};
        let value=SavedDisplayPreferences{display:None,graphics:Some(custom)};
        assert_eq!(decode::<SavedDisplayPreferences>(&encode(&value).unwrap()).unwrap(),value);
        let mut invalid=display();invalid.width=1;
        assert!(encode(&SavedDisplayPreferences{display:Some(invalid),graphics:None}).is_err());
        assert!(decode::<SavedDisplayPreferences>(b"FOREST_LOCAL_DISPLAY_V2\nversion=1\n").is_err());
        assert!(decode::<SavedDisplayPreferences>(b"FOREST_LOCAL_DISPLAY_V1\nversion=1\nforeign=true\n").is_err());
        assert!(!repairable_owned_marker(b"FOREST_LOCAL_DISPLAY_V2\nversion=2\n",b"FOREST_LOCAL_DISPLAY_V1\n"));
        assert!(!repairable_owned_marker(b"FOREST_LOCAL_DISPLAY_V1\nversion=2\n",b"FOREST_LOCAL_DISPLAY_V1\n"));
        assert!(repairable_owned_marker(b"FOREST_LOCAL_DISPLAY_V1\nversion=1\n[display\n",b"FOREST_LOCAL_DISPLAY_V1\n"));
    }
    #[test]
    fn private_v1_cap_compatibility_and_custom_bounds(){
        let old=r#"version=1
[display]
mode="windowed"
width=1280
height=720
monitor_index=0
monitor_key="monitor-0"
sync="vsync"
frame_cap="fps60"
"#;
        assert_eq!(SavedDisplayPreferences::decode_body(old).unwrap().display,Some(display()));
        for numeric in [30u16,31,90,111,144,165,240,359,360]{
            let cap=FrameCap::from_fps(numeric).unwrap();
            let value=SavedDisplayPreferences{display:Some(DisplaySettings{frame_cap:cap,..display()}),graphics:None};
            assert_eq!(decode::<SavedDisplayPreferences>(&encode(&value).unwrap()).unwrap(),value);
        }
        for numeric in [0u16,29,361,65535]{
            let invalid=SavedDisplayPreferences{display:Some(DisplaySettings{frame_cap:FrameCap::Custom(numeric),..display()}),graphics:None};
            assert!(encode(&invalid).is_err());
            assert!(SavedDisplayPreferences::decode_body(&old.replace("\"fps60\"",&format!("{{custom={numeric}}}"))).is_err());
        }
    }
    #[test]
    fn control_and_display_cannot_decode_each_others_markers(){
        use crate::control_settings::ControlSettings;
        let control=ControlSettings::default();let bytes=encode(&control).unwrap();
        assert!(decode::<ControlSettings>(&bytes).is_ok());
        assert!(decode::<SavedDisplayPreferences>(&bytes).is_err());
        let actual=SavedDisplayPreferences{display:Some(display()),graphics:None};
        assert!(decode::<ControlSettings>(&encode(&actual).unwrap()).is_err());
    }
}
