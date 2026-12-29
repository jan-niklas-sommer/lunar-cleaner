//! E270 local presentation-only volume groups. The existing GlobalVolume is
//! the only live master. No gameplay/checkpoint/network state or second mixer.
use super::*;
use std::{fs::{self,File,Metadata,OpenOptions},io::{Read,Write},sync::atomic::{AtomicU64,Ordering}};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum AudioGroup{Ui,World,Tools,Machines,Ambience}
impl AudioGroup{
    const fn index(self)->usize{match self{Self::Ui=>0,Self::World=>1,Self::Tools=>2,Self::Machines=>3,Self::Ambience=>4}}
}
#[derive(Resource,Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct NativeAudioGroups{values:[u8;5]}
impl Default for NativeAudioGroups{fn default()->Self{Self{values:[100;5]}}}
impl NativeAudioGroups{
    pub(crate) fn percent(self,group:AudioGroup)->u8{self.values[group.index()]}
    pub(crate) fn gain(self,group:AudioGroup)->f32{
        let local=f32::from(self.percent(group))/100.;
        match group{AudioGroup::Ui|AudioGroup::World=>local,
            AudioGroup::Tools|AudioGroup::Machines|AudioGroup::Ambience=>local*f32::from(self.percent(AudioGroup::World))/100.}
    }
}
/// Read-only consumers see unity on the explicitly unchanged historical path.
pub(crate) fn group_gain(world:&World,group:AudioGroup)->f32{
    world.get_resource::<NativeAudioGroups>().map_or(1.,|g|g.gain(group))
}

// Optional user-selected private preference. No selected path = no disk
// access at all; no pending file or overwrite until an actual typed action.
const PATH_KEY:&str="FOREST_BOOK_AUDIO_FILE";
const MARKER_BYTES:usize=b"FOREST_LOCAL_AUDIO_V1\nmaster=100\nui=100\nworld=100\ntools=100\nmachines=100\nambience=100\n".len();
type Marker=[u8;MARKER_BYTES];
static NEXT_TEMP:AtomicU64=AtomicU64::new(0);
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct Saved{master:u8,groups:NativeAudioGroups}
fn marker(v:Saved)->Marker{
    let [ui,world,tools,machines,ambience]=v.groups.values;
    format!("FOREST_LOCAL_AUDIO_V1\nmaster={:03}\nui={ui:03}\nworld={world:03}\ntools={tools:03}\nmachines={machines:03}\nambience={ambience:03}\n",v.master)
        .into_bytes().try_into().expect("bounded audio marker")
}
fn parse_marker(bytes:&[u8])->Result<Saved,String>{
    let mut lines=std::str::from_utf8(bytes).map_err(|_|"invalid private audio marker UTF-8")?.split_terminator('\n');
    if lines.next()!=Some("FOREST_LOCAL_AUDIO_V1"){return Err("invalid private audio preference marker".into());}
    let mut values=[0;6];
    for (i,key) in ["master=","ui=","world=","tools=","machines=","ambience="].into_iter().enumerate(){
        let v=lines.next().and_then(|line|line.strip_prefix(key)).ok_or("missing exact audio group")?;
        if v.len()!=3||!v.as_bytes().iter().all(u8::is_ascii_digit){return Err("invalid private audio percent".into());}
        values[i]=v.parse::<u8>().ok().filter(|v|*v<=100).ok_or("audio percent outside 0..100")?;
    }
    let [master,ui,world,tools,machines,ambience]=values;
    let saved=Saved{master,groups:NativeAudioGroups{values:[ui,world,tools,machines,ambience]}};
    if lines.next().is_some()||marker(saved).as_slice()!=bytes{return Err("non-canonical private audio marker".into());}
    Ok(saved)
}
#[derive(Resource)]
struct NativeAudioPreference{path:Option<NativePreferencePath>,expected:Option<Marker>}
fn same_path(a:&Path,b:&Path)->bool{
    #[cfg(windows)] {return a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy());}
    #[cfg(not(windows))] {a==b}
}
fn reparse(m:&Metadata)->bool{
    if m.file_type().is_symlink(){return true;}
    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;return m.file_attributes()&0x400!=0;}
    #[cfg(not(windows))] {false}
}
fn selected_path(value:&std::ffi::OsStr)->Result<PathBuf,String>{
    let path=private_join_path(Path::new(value)).map_err(|_|"audio preference needs an explicit absolute private path in an existing user-home directory")?;
    if path.extension().and_then(|v|v.to_str())!=Some("forest-audio")
        ||path.file_name().and_then(|v|v.to_str()).is_none_or(|v|v.ends_with('.')||v.ends_with(' ')){
        return Err("audio preference requires a separate .forest-audio file".into());
    }
    let parent=path.parent().ok_or("audio preference parent missing")?;
    let m=fs::symlink_metadata(parent).map_err(|_|"audio preference parent unavailable")?;
    if !m.is_dir()||reparse(&m){return Err("audio preference parent must be an unredirected directory".into());}
    Ok(path)
}
fn read_marker(path:&Path)->Result<Option<Marker>,String>{
    let before=match fs::symlink_metadata(path){
        Ok(m)=>m,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),
        Err(_)=>return Err("private audio preference cannot be inspected".into()),
    };
    if !before.is_file()||reparse(&before)||before.len()!=MARKER_BYTES as u64
        ||!fs::canonicalize(path).is_ok_and(|p|same_path(&p,path)){return Err("invalid or redirected private audio preference".into());}
    let mut options=OpenOptions::new();options.read(true);
    #[cfg(windows)] {use std::os::windows::fs::OpenOptionsExt;options.custom_flags(0x0020_0000);}
    let file=options.open(path).map_err(|_|"private audio preference cannot be read")?;
    let opened=file.metadata().map_err(|_|"private audio preference metadata unavailable")?;
    if !opened.is_file()||reparse(&opened)||opened.len()!=MARKER_BYTES as u64{return Err("private audio preference changed during read".into());}
    let mut bytes=Vec::with_capacity(MARKER_BYTES+1);
    file.take(MARKER_BYTES as u64+1).read_to_end(&mut bytes).map_err(|_|"private audio preference unreadable")?;
    parse_marker(&bytes)?;
    Ok(Some(bytes.try_into().map_err(|_|"private audio preference length changed")?))
}
fn create_pending(path:&Path)->Result<(PathBuf,File),String>{
    let parent=path.parent().ok_or("audio preference parent missing")?;
    for _ in 0..16{
        let nonce=NEXT_TEMP.fetch_add(1,Ordering::Relaxed);
        let pending=parent.join(format!(".forest-audio-{}-{nonce}.pending",std::process::id()));
        let mut options=OpenOptions::new();options.write(true).create_new(true);
        #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;options.mode(0o600);}
        match options.open(&pending){
            Ok(file)=>return Ok((pending,file)),
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,
            Err(_)=>return Err("private audio preference could not create its own pending file".into()),
        }
    }Err("private audio preference pending-name limit reached".into())
}
fn persist(selection:&NativePreferencePath,expected:Option<Marker>,wanted:Marker)->Result<(),String>{
    let path=selection.path();
    let kind=product_startup::ProductPreferenceKind::Audio;
    if !same_path(&selection.revalidate(kind,selected_path)?,path){return Err("private audio preference location changed".into());}
    if read_marker(path)?!=expected{return Err("private audio preference changed; restart or choose a separate file".into());}
    let (pending,mut file)=create_pending(path)?;
    let write=file.write_all(&wanted).and_then(|_|file.sync_all());drop(file);
    let mut moved=false;
    let result=write.map_err(|_|"private audio preference write failed".to_owned()).and_then(|_|{
        if !same_path(&selection.revalidate(kind,selected_path)?,path)||read_marker(path)?!=expected{return Err("private audio preference changed before publication".into());}
        if expected.is_none(){fs::hard_link(&pending,path).map_err(|_|"private audio preference could not be published without overwrite".to_owned())?;}
        else{fs::rename(&pending,path).map_err(|_|"private audio preference replacement failed".to_owned())?;moved=true;}
        if read_marker(path)?!=Some(wanted){return Err("published audio preference readback changed".into());}
        Ok(())
    });
    if !moved{let _=fs::remove_file(&pending);}
    result
}
fn actual_master(world:&World)->Result<u8,String>{
    let gain=world.get_resource::<GlobalVolume>().ok_or("actual master audio missing")?.volume.to_linear();
    if !gain.is_finite()||!(0. ..=1.).contains(&gain){return Err("actual master audio outside 0..100".into());}
    Ok((gain*100.).round() as u8)
}
pub(crate) fn install(app:&mut App)->Result<(),String>{
    install_selected(app,||std::env::var_os(PATH_KEY).map(|p|selected_path(&p).map(NativePreferencePath::Candidate)).transpose())
}
pub(super) fn install_product(app:&mut App,file:product_startup::ProductPreferenceFile)->Result<(),String>{
    install_selected(app,||{file.revalidate(product_startup::ProductPreferenceKind::Audio)?;Ok(Some(NativePreferencePath::Product(file)))})
}
fn install_selected(app:&mut App,choose:impl FnOnce()->Result<Option<NativePreferencePath>,String>)->Result<(),String>{
    if app.world().contains_resource::<NativeAudioGroups>()||app.world().contains_resource::<NativeAudioPreference>(){
        return Err("duplicate actual native audio groups".into());}
    let path=choose()?;
    let expected=path.as_ref().map(|p|read_marker(p.path())).transpose()?.flatten();
    actual_master(app.world())?;
    let saved=expected.as_ref().map(|b|parse_marker(b)).transpose()?;
    let groups=saved.map_or_else(NativeAudioGroups::default,|s|s.groups);
    if let Some(saved)=saved{app.world_mut().resource_mut::<GlobalVolume>().volume=Volume::Linear(f32::from(saved.master)/100.);}
    app.insert_resource(groups).insert_resource(NativeAudioPreference{path,expected});
    Ok(())
}
fn persist_selected(world:&mut World,saved:Saved)->Result<(),String>{
    let p=world.get_resource::<NativeAudioPreference>().ok_or("local audio preference not connected")?;
    if let Some(path)=p.path.as_ref(){
        let wanted=marker(saved);persist(path,p.expected,wanted)?;
        world.resource_mut::<NativeAudioPreference>().expected=Some(wanted);
    }Ok(())
}
/// Future real typed UI actions only. No UI/install hook writes the user's
/// file without a changed accepted setting and successful exact readback.
pub(crate) fn apply_group(world:&mut World,group:AudioGroup,percent:u8)->Result<(),String>{
    if percent>100{return Err("audio group outside 0..100".into());}
    let mut groups=*world.get_resource::<NativeAudioGroups>().ok_or("actual audio groups missing")?;
    if groups.percent(group)==percent{return Ok(());}
    groups.values[group.index()]=percent;
    let master=actual_master(world)?;persist_selected(world,Saved{master,groups})?;
    world.resource_mut::<NativeAudioGroups>().set_if_neq(groups);Ok(())
}
pub(crate) fn apply_master(world:&mut World,percent:u8)->Result<(),String>{
    if percent>100{return Err("master audio outside 0..100".into());}
    let groups=*world.get_resource::<NativeAudioGroups>().ok_or("actual audio groups missing")?;
    if actual_master(world)?==percent{return Ok(());}
    persist_selected(world,Saved{master:percent,groups})?;
    world.resource_mut::<GlobalVolume>().volume=Volume::Linear(f32::from(percent)/100.);Ok(())
}
#[cfg(test)]
mod source_tests{
    use super::*;
    #[test]
    fn bounded_marker_and_world_parent_but_not_ui(){
        let saved=Saved{master:80,groups:NativeAudioGroups{values:[75,50,20,90,100]}};
        assert_eq!(parse_marker(&marker(saved)).unwrap(),saved);
        assert_eq!(saved.groups.gain(AudioGroup::Ui),0.75);
        assert_eq!(saved.groups.gain(AudioGroup::World),0.5);
        assert!((saved.groups.gain(AudioGroup::Tools)-0.1).abs()<1e-6);
        assert!((saved.groups.gain(AudioGroup::Machines)-0.45).abs()<1e-6);
        assert_eq!(saved.groups.gain(AudioGroup::Ambience),0.5);
        let mut bad=marker(saved);bad[0]=b'X';assert!(parse_marker(&bad).is_err());
    }
}
