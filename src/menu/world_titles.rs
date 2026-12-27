//! Local fieldbook aliases, not saved world state, authority or a network DTO.
//! An alias is attached to one exact existing ModeSlot. Marked contexts keep
//! aliases in RAM; no new E234 permitted files or profile migration.
use crate::{
    menu::navigation::WorldEntry,
    save::ModeSlot,
    session::{Role, mode::{ModeRecord,Transition,WorldId,WorldMode}},
    test_world::{self,Context},
};
use serde::{Deserialize,Serialize};
use std::{
    fs::{self,File,OpenOptions},
    io::{Read,Write},
    path::{Path,PathBuf},
    time::{Duration,Instant},
};

const FORMAT:&str="EISPLANET-WORLD-TITLE-V1";
pub(crate) const MAX_CHARS:usize=32;
const MAX_BYTES:u64=1024;
const MAX_ALIASES:usize=64;

pub(crate) fn normalize(raw:&str)->Result<String,String>{
    // Reject line breaks/control/bidi and misleading hidden format separators,
    // including before trim. Ordinary accented names and spaces are accepted.
    if raw.chars().any(|c|c.is_control()||matches!(c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{feff}')){
        return Err("Invalid world title".into())
    }
    let title=raw.trim();
    if title.chars().count()>MAX_CHARS||title.len()>MAX_CHARS*4{
        return Err("World title too long".into())
    }
    Ok(title.into())
}
fn key(slot:ModeSlot)->String{
    format!("{}-{}{}",slot.mode.key(),slot.id.hex(),if slot.campaign_container{"-campaign"}else{"-volume"})
}
fn alias_path(ctx:&Context,slot:ModeSlot)->Result<PathBuf,String>{
    if ctx.is_isolated()||slot.mode==WorldMode::Sandbox{return Err("No disk title aliases for test worlds".into())}
    let saved=slot.path(ctx)?;
    ctx.check_save_path(&saved,false)?;
    let dir=saved.parent().ok_or("Missing local profile")?;
    test_world::local_dir(dir)?;
    let alias=dir.join(format!("world-title-v1-{}.toml",key(slot)));
    ctx.check_save_path(&alias,false)?;
    Ok(alias)
}
/// Actual saved file, not metadata from a filename or UI selection alone.
/// The full authoritative identity and checksum still belong to ordinary Load.
pub(crate) fn verified_saved(ctx:&Context,slot:ModeSlot)->Result<bool,String>{
    if (slot.mode==WorldMode::Sandbox)!=ctx.is_isolated(){return Ok(false)}
    let saved=slot.path(ctx)?;
    ctx.check_save_path(&saved,false)?;
    match fs::symlink_metadata(&saved){
        Err(err) if err.kind()==std::io::ErrorKind::NotFound=>Ok(false),
        Err(err)=>Err(err.to_string()),
        Ok(_)=>{
            test_world::local_dir(saved.parent().ok_or("Missing local profile")?)?;
            test_world::regular(&saved)?;
            Ok(crate::save::preview_header_with_context(&saved,ctx)?.is_some())
        }
    }
}
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Record{format:String,slot:String,title:String}
fn read_alias_at(path:&Path,slot:ModeSlot)->Result<Option<String>,String>{
    let dir=path.parent().ok_or("Missing local title directory")?;
    test_world::local_dir(dir)?;
    match fs::symlink_metadata(path){
        Err(err)if err.kind()==std::io::ErrorKind::NotFound=>return Ok(None),
        Err(err)=>return Err(err.to_string()),
        Ok(_)=>test_world::regular(path)?,
    }
    let mut file=File::open(path).map_err(|e|e.to_string())?;
    if file.metadata().map_err(|e|e.to_string())?.len()>MAX_BYTES{return Err("Local title file too large".into())}
    let mut text=String::new();
    (&mut file).take(MAX_BYTES+1).read_to_string(&mut text).map_err(|e|e.to_string())?;
    if text.len() as u64>MAX_BYTES{return Err("Local title file too large".into())}
    let record:Record=toml::from_str(&text).map_err(|_|"Unrecognized local title file")?;
    if record.format!=FORMAT||record.slot!=key(slot)||normalize(&record.title)?!=record.title{
        return Err("Unrecognized local title file".into())
    }
    Ok(Some(record.title))
}
struct Lock(PathBuf);
impl Drop for Lock{fn drop(&mut self){let _=fs::remove_file(&self.0);}}
fn write_alias_at(path:&Path,slot:ModeSlot,expected:Option<&str>,raw:&str)->Result<(),String>{
    let title=normalize(raw)?;
    let dir=path.parent().ok_or("Missing local title directory")?;
    test_world::local_dir(dir)?;
    // Serialize only writers for this exact alias; a stale/foreign lock is
    // never deleted to force a write. No save file is opened for writing.
    let lock_path=path.with_extension("title-lock");
    let lock_file=OpenOptions::new().write(true).create_new(true).open(&lock_path)
        .map_err(|_|"Local title is busy; existing name kept")?;
    drop(lock_file);let _lock=Lock(lock_path);
    if read_alias_at(path,slot)?.as_deref()!=expected{return Err("Local title changed; reopen the selected world".into())}
    let data=toml::to_string(&Record{format:FORMAT.into(),slot:key(slot),title}).map_err(|e|e.to_string())?;
    if data.len() as u64>MAX_BYTES{return Err("Local title file too large".into())}
    let mut token=[0;16];getrandom::fill(&mut token).map_err(|e|e.to_string())?;
    let token:String=token.iter().map(|b|format!("{b:02x}")).collect();
    let temp=dir.join(format!("world-title-v1-{token}.tmp"));
    let mut file=OpenOptions::new().write(true).create_new(true).open(&temp).map_err(|e|e.to_string())?;
    let result=(||->Result<(),String>{
        file.write_all(data.as_bytes()).and_then(|_|file.sync_all()).map_err(|e|e.to_string())?;
        drop(file);
        // Recheck the real path and expected bytes immediately before publish.
        test_world::local_dir(dir)?;
        if read_alias_at(path,slot)?.as_deref()!=expected{return Err("Local title changed; existing name kept".into())}
        if expected.is_none(){
            // Atomically create the first alias, never replace a file that
            // appeared after our absence check.
            fs::hard_link(&temp,path).map_err(|e|e.to_string())?;
            fs::remove_file(&temp).map_err(|e|e.to_string())
        }else{
            fs::rename(&temp,path).map_err(|e|e.to_string())
        }
    })();
    if result.is_err(){let _=fs::remove_file(&temp);}
    result
}

#[derive(Clone,Debug,Default,PartialEq,Eq)]
pub(crate) struct Titles(Vec<(ModeSlot,String)>);
impl Titles{
    pub(crate) fn raw(&self,slot:ModeSlot)->Option<&str>{
        self.0.iter().find(|(s,_)|*s==slot).map(|(_,v)|v.as_str())
    }
    pub(crate) fn display(&self,slot:ModeSlot)->Option<&str>{self.raw(slot).filter(|s|!s.is_empty())}
    fn set(&mut self,slot:ModeSlot,title:String)->Result<(),String>{
        if let Some((_,v))=self.0.iter_mut().find(|(s,_)|*s==slot){*v=title;return Ok(())}
        if self.0.len()>=MAX_ALIASES{return Err("Too many local titles".into())}
        self.0.push((slot,title));Ok(())
    }
    pub(crate) fn refresh(&mut self,ctx:&Context,entries:&[WorldEntry]){
        if ctx.is_isolated(){
            self.0.retain(|(slot,_)|entries.iter().any(|e|e.slot==*slot&&e.available));
            return
        }
        let mut next=Self::default();
        for e in entries.iter().filter(|e|e.available).take(MAX_ALIASES){
            if let Ok(Some(title))=alias_path(ctx,e.slot).and_then(|p|read_alias_at(&p,e.slot)){
                let _=next.set(e.slot,title);
            }
        }
        *self=next;
    }
    pub(crate) fn name(&mut self,ctx:&Context,slot:ModeSlot,expected:Option<&str>,title:&str)->Result<(),String>{
        let title=normalize(title)?;
        if !verified_saved(ctx,slot)?{return Err("Saved world no longer available".into())}
        if self.raw(slot)!=expected{return Err("Local title changed; reopen the selected world".into())}
        if self.raw(slot).is_none()&&self.0.len()>=MAX_ALIASES{return Err("Too many local titles".into())}
        if !ctx.is_isolated(){
            write_alias_at(&alias_path(ctx,slot)?,slot,expected,&title)?;
        }
        self.set(slot,title)
    }
}

/// A creation title waits for the exact newly created *actual* ModeRecord,
/// then only its first published and header-verified save can receive it.
#[derive(Clone,Debug)]
pub(crate) struct PendingTitle{
    id:WorldId, mode:WorldMode, title:String,
    slot:Option<ModeSlot>,
    next_probe:Instant,
}
impl PendingTitle{
    pub(crate) fn prepare(ctx:&Context,id:WorldId,mode:WorldMode,raw:&str)->Result<Option<Self>,String>{
        let title=normalize(raw)?;
        if title.is_empty(){return Ok(None)}
        // Same immutable mode normalization as ModePreview::inspect:
        // actual marked contexts produce Sandbox slots, not the requested
        // official/freeplay label. Association still checks the actual record.
        let mode=if ctx.is_isolated(){WorldMode::Sandbox}else{mode};
        for campaign_container in [false,true]{
            let path=ModeSlot{mode,id,campaign_container}.path(ctx)?;
            if !fs::symlink_metadata(path).is_err_and(|e|e.kind()==std::io::ErrorKind::NotFound){
                return Err("New world title cannot replace an existing slot".into())
            }
        }
        Ok(Some(Self{id,mode,title,slot:None,next_probe:Instant::now()}))
    }
    pub(crate) fn associate(&mut self,record:&ModeRecord,role:Role,campaign_container:bool)->bool{
        if role==Role::Guest||record.id()!=self.id||record.mode()!=self.mode||record.transition()!=Transition::Fresh{return false}
        let slot=ModeSlot{mode:self.mode,id:self.id,campaign_container};
        if self.slot.is_some_and(|s|s!=slot){return false}
        self.slot=Some(slot);true
    }
    pub(crate) fn associated(&self)->bool{self.slot.is_some()}
    pub(crate) fn probe_due(&mut self,force:bool)->bool{
        let now=Instant::now();
        if !force&&now<self.next_probe{return false}
        self.next_probe=now+Duration::from_secs(1);true
    }
    pub(crate) fn publish(&self,ctx:&Context,titles:&mut Titles)->Result<bool,String>{
        let Some(slot)=self.slot else{return Ok(false)};
        if !verified_saved(ctx,slot)?{return Ok(false)}
        // Creation never overwrites even an explicitly empty earlier alias.
        titles.name(ctx,slot,None,&self.title)?;Ok(true)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn slot(n:u8)->ModeSlot{ModeSlot{mode:WorldMode::Campaign,id:WorldId::checked([n;16]).unwrap(),campaign_container:true}}
    #[test]
    fn e237_local_title_atomic_roundtrip_and_foreign_record_rejection(){
        let fixture=crate::test_world::fixture::Fixture::new(test_world::Mode::Review);
        // Same low-level atomic writer used by normal profiles; isolated
        // disposable fixture only. No ordinary profile or save is touched.
        let path=fixture.root.join("title.toml");
        let s=slot(1);
        assert!(read_alias_at(&path,s).unwrap().is_none());
        write_alias_at(&path,s,None,"  Küstenforschung  ").unwrap();
        assert_eq!(read_alias_at(&path,s).unwrap().as_deref(),Some("Küstenforschung"));
        let old=fs::read(&path).unwrap();
        assert!(write_alias_at(&path,s,None,"automatic overwrite").is_err());
        assert!(write_alias_at(&path,slot(2),Some("Küstenforschung"),"wrong slot").is_err());
        assert_eq!(fs::read(&path).unwrap(),old);
        write_alias_at(&path,s,Some("Küstenforschung"),"Northern station").unwrap();
        write_alias_at(&path,s,Some("Northern station"),"").unwrap();
        assert_eq!(read_alias_at(&path,s).unwrap().as_deref(),Some(""));
        let untouched=b"not an owned title file";
        fs::write(&path,untouched).unwrap();
        assert!(write_alias_at(&path,s,None,"unverified").is_err());
        assert_eq!(fs::read(&path).unwrap(),untouched);
        let link=fixture.root.join("linked-title.toml");
        fs::hard_link(&path,&link).unwrap();
        assert!(read_alias_at(&link,s).is_err());
        assert!(write_alias_at(&link,s,None,"must not replace link").is_err());
        assert_eq!(fs::read(&path).unwrap(),untouched);
        assert!(normalize("test\nname").is_err());assert!(normalize("a\u{202e}b").is_err());
        assert!(normalize(&"a".repeat(33)).is_err());
    }
    #[test]
    fn e237_creation_alias_binds_only_real_published_mode_slot_without_save_changes(){
        use bevy::prelude::*;
        use crate::{balancing::strata::WorldSeed,economy::ledger::Ledger,shop::Inventory,session::{LocalRoundPlan,SessionPlugin,ReplicateAppExt,Players,FrozenCampaignProfile,types::PlayerId},vehicles::fleet::Fleet};
        let fixture=crate::test_world::fixture::Fixture::new(test_world::Mode::Sandbox);
        let ctx=fixture.context();
        let mut a=App::new();
        a.add_plugins((MinimalPlugins,bevy::state::app::StatesPlugin,SessionPlugin,crate::net::sync::SyncPlugin))
            .insert_resource(ctx.clone()).init_resource::<crate::input::Toasts>()
            .replicate::<Ledger>("konto").replicate::<Inventory>("bestand").replicate::<Fleet>("flotte");
        let frozen=crate::save::presets::build(crate::save::presets::PresetKind::TinyWorld,WorldSeed(237)).unwrap().freeze();
        let plan=LocalRoundPlan::prepare_mode(frozen,WorldMode::Sandbox,&ctx).unwrap();
        let id=plan.mode_id().unwrap();
        let mut pending=PendingTitle::prepare(&ctx,id,WorldMode::Freeplay,"Northern Station").unwrap().unwrap();
        plan.install(a.world_mut(),Role::Solo).unwrap();
        a.world_mut().run_schedule(StateTransition);
        let w=a.world_mut();
        w.resource_mut::<Inventory>().tools.insert("atem".into());
        let spawn=crate::game::home_base::spawn_for(w,PlayerId::HOST);
        w.resource_mut::<Players>().join(PlayerId::HOST,spawn);
        let record=w.resource::<ModeRecord>().clone();
        let campaign=w.contains_resource::<FrozenCampaignProfile>();
        assert!(!pending.associate(&record,Role::Guest,campaign));
        assert!(pending.associate(&record,Role::Solo,campaign));
        let slot=ModeSlot{mode:WorldMode::Sandbox,id,campaign_container:campaign};
        let mut titles=Titles::default();
        assert!(!pending.publish(&ctx,&mut titles).unwrap());
        let path=slot.path(&ctx).unwrap();
        crate::save::save(w,&path).unwrap();
        let bytes=fs::read(&path).unwrap();
        assert!(pending.publish(&ctx,&mut titles).unwrap());
        assert_eq!(titles.display(slot),Some("Northern Station"));
        assert!(pending.publish(&ctx,&mut titles).is_err());
        titles.name(&ctx,slot,Some("Northern Station"),"Cozy Base").unwrap();
        assert_eq!(titles.display(slot),Some("Cozy Base"));
        assert_eq!(fs::read(&path).unwrap(),bytes);
        assert_eq!(w.resource::<ModeRecord>(),&record);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(),1);
    }
    #[test]
    fn e237_local_creation_title_never_names_unsaved_or_other_slot(){
        let fixture=crate::test_world::fixture::Fixture::new(test_world::Mode::Sandbox);
        let ctx=fixture.context();
        let id=WorldId::checked([7;16]).unwrap();
        let s=ModeSlot{mode:WorldMode::Sandbox,id,campaign_container:false};
        let pending=PendingTitle::prepare(&ctx,id,WorldMode::Sandbox,"My new world").unwrap().unwrap();
        assert!(!pending.associated());
        let mut titles=Titles::default();
        assert!(!pending.publish(&ctx,&mut titles).unwrap());
        assert!(titles.display(s).is_none());
        assert!(titles.name(&ctx,s,None,"never saved").is_err());
        assert!(alias_path(&ctx,s).is_err());
        assert!(PendingTitle::prepare(&ctx,id,WorldMode::Sandbox,"").unwrap().is_none());
    }
}
