//! E265 native local language preference. The actual ForestBookLanguage is
//! the only presentation selection; this helper owns only the optional
//! explicitly named private preference path and last verified disk marker.
//! No legacy Settings/save/network owner, no asset or world mutation.
use super::*;
use crate::{cozy_menu::ForestBookLanguage,locale::Language};
use std::{fs::{self,File,Metadata,OpenOptions},io::{Read,Write},sync::atomic::{AtomicU64,Ordering}};

const PATH_KEY:&str="FOREST_BOOK_LANGUAGE_FILE";
const MARKER_BYTES:usize=b"FOREST_LOCAL_LANGUAGE_V1\nde\n".len();
type Marker=[u8;MARKER_BYTES];
static NEXT_TEMP:AtomicU64=AtomicU64::new(0);
fn marker(language:Language)->Marker{
    match language{Language::De=>*b"FOREST_LOCAL_LANGUAGE_V1\nde\n",Language::En=>*b"FOREST_LOCAL_LANGUAGE_V1\nen\n"}
}
fn parse_marker(bytes:&[u8])->Result<Language,String>{
    if bytes==marker(Language::De).as_slice(){Ok(Language::De)}
    else if bytes==marker(Language::En).as_slice(){Ok(Language::En)}
    else{Err("invalid Forest language preference marker; existing file is not changed".into())}
}
#[derive(Resource)]
struct NativeLanguagePreference{
    path:Option<NativePreferencePath>,
    // Optimistic comparison against the exact marker actually read from our
    // selected file, NOT another mutable/current language selection.
    expected:Option<Marker>,
}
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
    let path=private_join_path(Path::new(value)).map_err(|_|"language preference needs an explicit absolute private path in an existing user-home directory")?;
    if path.extension().and_then(|v|v.to_str())!=Some("forest-language")
        ||path.file_name().and_then(|v|v.to_str()).is_none_or(|v|v.ends_with('.')||v.ends_with(' ')){
        return Err("language preference requires a separate .forest-language file".into());
    }
    let parent=path.parent().ok_or("language preference parent missing")?;
    let m=fs::symlink_metadata(parent).map_err(|_|"language preference parent unavailable")?;
    if !m.is_dir()||reparse(&m){return Err("language preference parent must be an unredirected directory".into());}
    Ok(path)
}
/// Only our exact bounded marker may be opened as an existing preference.
/// A renamed/replaced/reparse/nonregular target is never a reset instruction.
fn read_marker(path:&Path)->Result<Option<Marker>,String>{
    let before=match fs::symlink_metadata(path){
        Ok(m)=>m,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),
        Err(_)=>return Err("private language preference cannot be inspected".into()),
    };
    if !before.is_file()||reparse(&before)||before.len()!=MARKER_BYTES as u64
        ||!fs::canonicalize(path).is_ok_and(|p|same_path(&p,path)){
        return Err("invalid or redirected private language preference".into());
    }
    let mut options=OpenOptions::new();options.read(true);
    #[cfg(windows)] {use std::os::windows::fs::OpenOptionsExt;options.custom_flags(0x0020_0000);}
    let file=options.open(path).map_err(|_|"private language preference cannot be read")?;
    let opened=file.metadata().map_err(|_|"private language preference metadata unavailable")?;
    if !opened.is_file()||reparse(&opened)||opened.len()!=MARKER_BYTES as u64{return Err("private language preference changed during read".into());}
    let mut bytes=Vec::with_capacity(MARKER_BYTES+1);
    file.take(MARKER_BYTES as u64+1).read_to_end(&mut bytes).map_err(|_|"private language preference unreadable")?;
    parse_marker(&bytes)?;
    Ok(Some(bytes.try_into().map_err(|_|"private language preference length changed")?))
}
fn create_pending(path:&Path)->Result<(PathBuf,File),String>{
    let parent=path.parent().ok_or("language preference parent missing")?;
    // Never open/truncate an existing path, including a previous crash or
    // another process. A bounded unique name is created beside our target.
    for _ in 0..16{
        let nonce=NEXT_TEMP.fetch_add(1,Ordering::Relaxed);
        let pending=parent.join(format!(".forest-language-{}-{nonce}.pending",std::process::id()));
        let mut options=OpenOptions::new();options.write(true).create_new(true);
        #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; options.mode(0o600); }
        match options.open(&pending){
            Ok(file)=>return Ok((pending,file)),
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,
            Err(_)=>return Err("private language preference could not create its own pending file".into()),
        }
    }
    Err("private language preference pending-name limit reached".into())
}
fn persist(selection:&NativePreferencePath,expected:Option<Marker>,wanted:Marker)->Result<(),String>{
    // Recheck the selected private location; the typed future product root
    // never falls back to the currently explicit candidate env resolver.
    let path=selection.path();
    let kind=product_startup::ProductPreferenceKind::Language;
    if !same_path(&selection.revalidate(kind,selected_path)?,path){return Err("private language preference location changed".into());}
    if read_marker(path)?!=expected{return Err("private language preference changed; restart or choose a separate file".into());}
    let (pending,mut file)=create_pending(path)?;
    let write=file.write_all(&wanted).and_then(|_|file.sync_all());drop(file);
    let mut moved=false;
    let result=write.map_err(|_|"private language preference write failed".to_owned()).and_then(|_|{
        // Reconfirm the exact previously seen owned marker immediately
        // before publication. First creation never clobbers a new file.
        if !same_path(&selection.revalidate(kind,selected_path)?,path)||read_marker(path)?!=expected{
            return Err("private language preference changed before publication".into());}
        if expected.is_none(){fs::hard_link(&pending,path).map_err(|_|"private language preference could not be published without overwrite".to_owned())?;}
        else{fs::rename(&pending,path).map_err(|_|"private language preference replacement failed".to_owned())?;moved=true;}
        if read_marker(path)?!=Some(wanted){return Err("published language preference readback changed".into());}
        Ok(())
    });
    // This exact path was exclusively created by this invocation. Never
    // remove a target, a legacy preference or another pending file. If
    // rename succeeded, do not access the old temporary name again.
    if !moved{let _=fs::remove_file(&pending);}
    result
}
/// Install once before the real FieldbookPlugin. No selected file = no disk
/// access at all and a German session default. A missing explicitly selected
/// new file is not created until an actual accepted language-button action.
pub(super) fn install(app:&mut App)->Result<(),String>{
    install_selected(app,||std::env::var_os(PATH_KEY).map(|p|selected_path(&p).map(NativePreferencePath::Candidate)).transpose())
}
/// Future approved product source only; same local marker, state and writer,
/// never its development environment path or a second language owner.
pub(super) fn install_product(app:&mut App,file:product_startup::ProductPreferenceFile)->Result<(),String>{
    install_selected(app,||{file.revalidate(product_startup::ProductPreferenceKind::Language)?;Ok(Some(NativePreferencePath::Product(file)))})
}
fn install_selected(app:&mut App,choose:impl FnOnce()->Result<Option<NativePreferencePath>,String>)->Result<(),String>{
    if app.world().contains_resource::<ForestBookLanguage>()||app.world().contains_resource::<NativeLanguagePreference>(){
        return Err("duplicate actual native language owner".into());
    }
    let path=choose()?;
    let expected=path.as_ref().map(|p|read_marker(p.path())).transpose()?.flatten();
    let language=expected.as_ref().map(|row|parse_marker(row)).transpose()?.unwrap_or_default();
    app.insert_resource(ForestBookLanguage(language)).insert_resource(NativeLanguagePreference{path,expected});
    Ok(())
}
pub(super) fn selected(world:&World)->Language{
    world.get_resource::<ForestBookLanguage>().map_or(Language::default(),|l|l.0)
}
/// Called only for an actual accepted typed Settings action. The one UI
/// language changes after optional exact successful durable readback; a
/// failure leaves the actual previous selection and diagnostic intact.
pub(super) fn apply(world:&mut World,language:Language)->Result<(),String>{
    let current=world.get_resource::<ForestBookLanguage>().ok_or("actual local language owner missing")?.0;
    let preference=world.get_resource::<NativeLanguagePreference>().ok_or("local language preference not connected")?;
    if current==language{return Ok(());}
    let wanted=marker(language);
    if let Some(path)=preference.path.as_ref(){
        persist(path,preference.expected,wanted)?;
        world.resource_mut::<NativeLanguagePreference>().expected=Some(wanted);
    }
    world.resource_mut::<ForestBookLanguage>().set_if_neq(ForestBookLanguage(language));
    Ok(())
}

#[cfg(test)]
mod marker_tests{
    use super::*;
    #[test]
    fn accepts_only_our_exact_language_marker(){
        for lang in [Language::De,Language::En]{assert_eq!(parse_marker(&marker(lang)).unwrap(),lang);}
        for bad in [b"de".as_slice(),b"FOREST_LOCAL_LANGUAGE_V1\nfr\n".as_slice(),b"FOREST_LOCAL_LANGUAGE_V1\nen\nextra".as_slice(),b"FOREST_LOCAL_LANGUAGE_V1\nen\r\n".as_slice()]{assert!(parse_marker(bad).is_err());}
    }
}
