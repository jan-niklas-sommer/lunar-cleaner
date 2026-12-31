 //! Developer-only actual fresh V2 Solo startup and separate cold checkpoint proof.
//! No purchases, synthetic readiness or desktop input. Save proof uses only actual fieldbook intents.
use super::*;
use cozy_menu::{FieldIntent,FieldState,ForestBookAccess,ForestBookIntent};
use bevy::{camera::{ClearColorConfig,visibility::RenderLayers},render::view::screenshot::ScreenshotCaptured};
use std::{io::Write,time::{Duration,Instant}};
use serde::{Serialize,Deserialize};

const FLAG:&str="FOREST_STATION_NATIVE_AUTOPROOF";
const ART_STAGE_FLAG:&str="FOREST_STATION_NATIVE_ART_STAGE";
const FINAL_ART_STAGE_FLAG:&str="FOREST_STATION_NATIVE_FINAL_ART_STAGE";
const SAVE_CREATE_FLAG:&str="FOREST_STATION_NATIVE_SAVE_CREATE";
const SAVE_RESTORE_FLAG:&str="FOREST_STATION_NATIVE_SAVE_RESTORE";
const SAVE_CHECKPOINT_SHA:&str="FOREST_STATION_NATIVE_SAVE_CHECKPOINT_SHA";
const SAVE_SNAPSHOT_SHA:&str="FOREST_STATION_NATIVE_SAVE_SNAPSHOT_SHA";
const SAVE_SNAPSHOT_NAME:&str="station-save-proof.snapshot";
const SAVE_TIMEOUT:Duration=Duration::from_secs(60);
const SNAPSHOT_MAX:usize=16*1024*1024;
const SLOT_NAME:&str="fleet-v2.forest-globe-paged-extended-solo-checkpoint";
const READY_TIMEOUT:Duration=Duration::from_secs(120);
const TOTAL_TIMEOUT:Duration=Duration::from_secs(420);

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum Decision{Wait,Start,Pass,Fail(&'static str)}
#[derive(Default)]
struct Driver{asked:bool,asked_at:Option<Duration>,progress:bool,stable:u8}
impl Driver{
    fn observe(&mut self,elapsed:Duration,ready_to_start:bool,progress:bool,ready_owner:bool,fault:bool,slot_present:bool,loading_failed:bool)->Decision{
        if slot_present{return Decision::Fail("private checkpoint unexpectedly appeared");}
        if fault{return Decision::Fail("actual native owner/render fault");}
        if loading_failed{return Decision::Fail("actual loading presentation failed");}
        if elapsed>=TOTAL_TIMEOUT{return Decision::Fail("native startup deadline");}
        if !self.asked{
            if elapsed>=READY_TIMEOUT{return Decision::Fail("native fresh access deadline");}
            if ready_to_start&&!progress{self.asked=true;self.asked_at=Some(elapsed);return Decision::Start;}
        }else{
            self.progress|=progress;
            if !self.progress&&ready_to_start&&self.asked_at.is_some_and(|at|elapsed.saturating_sub(at)>=Duration::from_secs(15)){
                return Decision::Fail("actual start intent was not accepted");
            }
            if self.progress&&!progress&&ready_to_start{return Decision::Fail("actual startup returned to fresh Home without release");}
            self.stable=if ready_owner{self.stable.saturating_add(1)}else{0};
            if self.stable>=3{return Decision::Pass;}
        }
        Decision::Wait
    }
}
// Read the actual E341 overlay camera after Paint, not just the pending
// model: opacity starts revealing before blocks_input() becomes false.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum CoverView{Missing,Opaque,Revealing,Off}
#[derive(Default)]
struct CoverWitness{epoch:Option<u64>,opaque:bool,submitted:bool,revealed:bool}
impl CoverWitness{
    fn observe(&mut self,asked:bool,epoch:Option<u64>,blocked:bool,receipt:bool,play:bool,cover:CoverView,assets:bool,camera:bool)->Result<(),&'static str>{
        if !asked{return Ok(());}
        if blocked!=epoch.is_some(){return Err("actual loading cover epoch inconsistent");}
        if let Some(id)=epoch{
            if self.epoch.is_some_and(|old|old!=id){return Err("actual loading cover epoch changed during startup");}
            self.epoch=Some(id);
        }
        if receipt&&epoch.is_none(){return Err("actual loading cover receipt has no current epoch");}
        if blocked&&cover==CoverView::Opaque{self.opaque=true;}
        self.submitted|=receipt;
        if blocked&&matches!(cover,CoverView::Missing|CoverView::Off){return Err("actual loading cover camera missing while blocked");}
        if !blocked&&cover!=CoverView::Off{return Err("actual loading cover camera inconsistent with dismissal");}
        let exposing=cover==CoverView::Revealing||(!blocked&&(self.opaque||self.submitted||play));
        if exposing{
            if !self.opaque||!self.submitted{return Err("scene exposed without an actual submitted opaque cover");}
            if !assets{return Err("scene exposed before actual local spawn assets ready");}
            if !camera{return Err("scene exposed without current world camera");}
            self.revealed=true;
        }
        Ok(())
    }
}
fn actual_cover(world:&mut World)->CoverView{
    let mut q=world.query::<(&Name,&Camera)>();
    let mut cameras=q.iter(world).filter(|(name,camera)|name.as_str()=="E341 fieldbook overlay only"&&camera.order==10_000);
    let Some((_,camera))=cameras.next()else{return CoverView::Missing;};
    if cameras.next().is_some(){return CoverView::Missing;}
    if !camera.is_active{return CoverView::Off;}
    if matches!(camera.clear_color,ClearColorConfig::Custom(c) if c.to_srgba().alpha>=1.){CoverView::Opaque}else{CoverView::Revealing}
}
// Observed read-only canonical state. This is diagnostic evidence, never a
// substitute checkpoint, decoder input, or authority. Keep exact compact
// Frost/story bytes rather than a second progress calculation.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
struct SaveSnapshot{seed:u64,profile:u64,epoch:u64,recipe:Vec<u8>,balance:u64,area:u64,earned_area:u64,spent:u64,
    source:u64,selected:usize,tools:Vec<bool>,frost:Vec<u8>,story:Vec<u8>,object_marks:Vec<(String,[u32;3],u32)>,
    foot:[f64;3],heading:[f64;3],grounded:bool,crouched:bool}
impl SaveSnapshot{
    fn current(world:&World)->Result<Self,String>{
        let play=world.get_resource::<NativeSessionPlay>().ok_or("actual save proof session missing")?;
        let actual=world.get_resource::<global_extended_owner::ExtendedSessionOwner>().ok_or("actual save proof owner missing")?;
        let id=actual.world_identity();
        let source=play.bridge.source_sequence().ok_or("actual save proof story source missing")?;
        let economy=play.bridge.economy().ok_or("actual save proof wallet missing")?;
        let area=economy.area();
        let frost=play.bridge.surface().ok_or("actual save proof frost missing")?;
        let story=play.bridge.story().ok_or("actual save proof story missing")?.checkpoint(frost,area).map_err(|e|e.to_string())?;
        let compact=frost.compact_snapshot(thaw::CompactFrostLimits{clear_runs:65536,mixed_tiles:65536,mixed_bytes:SNAPSHOT_MAX/2})?;
        let mark_read=play.bridge.confirmed_object_read().ok_or("actual save proof object marks missing")?;
        let mut object_marks=Vec::new();let mut overflow=false;
        if !mark_read.visit_marks(&mut |m|{if object_marks.len()>=65536{overflow=true;return;}
            object_marks.push((format!("{:?}",m.id),m.point_m.to_array().map(f32::to_bits),m.radius_m.to_bits()));})||overflow{
            return Err("actual save proof object marks unavailable or over bounded scope".into());}
        let hud=play.controls.hud(&play.bridge).map_err(|e|e.to_string())?;
        let body=hud.confirmed_local_pose.ok_or("actual save proof confirmed body missing")?;
        if !matches!(hud.phase,global_session_controls::SessionPhase::Solo)||!body.grounded||!body.foot_body.iter().chain(body.heading.iter()).all(|v|v.is_finite()){
            return Err("actual stationary Solo save proof body missing".into());}
        let encode=|e:postcard::Error|e.to_string();
        let recipe=postcard::to_stdvec(play.bridge.profile().identity()).map_err(encode)?;
        let frost=postcard::to_stdvec(&compact).map_err(encode)?;let story=postcard::to_stdvec(&story).map_err(encode)?;
        if frost.len()+story.len()+recipe.len()>SNAPSHOT_MAX/2{return Err("save proof selected read exceeds bounded size".into());}
        Ok(Self{seed:play.bridge.profile().identity().seed,profile:id.profile,epoch:id.epoch,recipe,
            balance:economy.balance().to_bits(),area:area.to_bits(),earned_area:economy.earning_area_m2().to_bits(),
            spent:economy.persistence_terms().2.to_bits(),source,selected:economy.selected_index(),
            tools:(0..economy.tools().len()).map(|i|economy.is_owned(i)).collect(),frost,story,object_marks,
            foot:body.foot_body,heading:body.heading,grounded:body.grounded,crouched:body.crouched})
    }
    fn canonical_matches(&self,other:&Self)->bool{
        self.seed==other.seed&&self.profile==other.profile&&self.epoch==other.epoch&&self.recipe==other.recipe
            &&self.balance==other.balance&&self.area==other.area&&self.earned_area==other.earned_area&&self.spent==other.spent
            &&self.tools==other.tools&&self.selected==other.selected&&self.source==other.source&&self.story==other.story
            &&self.frost==other.frost&&self.object_marks==other.object_marks
    }
    fn pose_delta(&self,other:&Self)->(f64,f64){
        let distance=self.foot.iter().zip(other.foot).map(|(a,b)|(a-b).powi(2)).sum::<f64>();
        let heading=self.heading.iter().zip(other.heading).map(|(a,b)|a*b).sum::<f64>();
        (distance.sqrt(),heading)
    }
    fn same(&self,other:&Self)->Result<(),&'static str>{
        if self.seed!=other.seed||self.profile!=other.profile||self.epoch!=other.epoch||self.recipe!=other.recipe{return Err("restored exact world identity differs");}
        if self.balance!=other.balance||self.area!=other.area||self.earned_area!=other.earned_area||self.spent!=other.spent||self.tools!=other.tools||self.selected!=other.selected{return Err("restored wallet, area, spend or selected ownership differs");}
        if self.source!=other.source||self.story!=other.story{return Err("restored source or actual story ledger differs");}
        if self.frost!=other.frost||self.object_marks!=other.object_marks{return Err("restored exact canonical Frost/object marks differ");}
        let distance=self.foot.iter().zip(other.foot).map(|(a,b)|(a-b).powi(2)).sum::<f64>();
        let heading=self.heading.iter().zip(other.heading).map(|(a,b)|a*b).sum::<f64>();
        if !distance.is_finite()||distance>0.02f64.powi(2)||!heading.is_finite()||heading<0.99999||self.grounded!=other.grounded||self.crouched!=other.crouched{return Err("restored actual body/heading differs");}
        Ok(())
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum SaveMode{None,Create,Restore}
fn save_mode(create:Option<&str>,restore:Option<&str>)->Result<SaveMode,&'static str>{
    match (create,restore){(None,None)=>Ok(SaveMode::None),(Some("1"),None)=>Ok(SaveMode::Create),(None,Some("1"))=>Ok(SaveMode::Restore),_=>Err("invalid or competing native save proof mode")}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum SavePhase{WaitPause,WaitSave,WaitLeave}
struct SaveCreate{phase:SavePhase,deadline:Instant,before:Option<SaveSnapshot>,first_sha:Option<String>}
struct RestoreEvidence{checkpoint_sha:String,snapshot:SaveSnapshot,snapshot_sha:String}
fn exact_sha(text:&str)->bool{text.len()==64&&text.bytes().all(|v|v.is_ascii_digit()||matches!(v,b'a'..=b'f'))}
fn ordinary_file(path:&Path,max:usize)->Result<(),String>{
    let meta=std::fs::symlink_metadata(path).map_err(|e|e.to_string())?;
    if !meta.file_type().is_file()||meta.len()==0||meta.len()>max as u64{return Err("invalid private save evidence file".into());}
    if path.canonicalize().map_err(|e|e.to_string())?.parent()!=path.parent().and_then(|p|p.canonicalize().ok()).as_deref(){return Err("redirected private save evidence file".into());}
    Ok(())
}
fn snapshot_path(slot:&Path)->Result<PathBuf,String>{slot.parent().map(|p|p.join(SAVE_SNAPSHOT_NAME)).ok_or("private save proof parent missing".into())}
fn restore_evidence(slot:&Path)->Result<RestoreEvidence,String>{
    let checkpoint_sha=std::env::var(SAVE_CHECKPOINT_SHA).map_err(|_|"missing cold exact checkpoint SHA")?;
    let snapshot_sha=std::env::var(SAVE_SNAPSHOT_SHA).map_err(|_|"missing cold exact snapshot SHA")?;
    if !exact_sha(&checkpoint_sha)||!exact_sha(&snapshot_sha){return Err("invalid cold exact SHA pins".into());}
    ordinary_file(slot,64*1024*1024)?;let path=snapshot_path(slot)?;ordinary_file(&path,SNAPSHOT_MAX)?;
    if super::qa::proof_sha_file(slot).as_deref()!=Some(&checkpoint_sha)||super::qa::proof_sha_file(&path).as_deref()!=Some(&snapshot_sha){return Err("private cold checkpoint or diagnostic snapshot SHA differs".into());}
    let bytes=std::fs::read(path).map_err(|e|e.to_string())?;
    let snapshot:SaveSnapshot=postcard::from_bytes(&bytes).map_err(|e|e.to_string())?;
    if postcard::to_stdvec(&snapshot).map_err(|e|e.to_string())?!=bytes{return Err("cold proof diagnostic snapshot noncanonical".into());}
    Ok(RestoreEvidence{checkpoint_sha,snapshot,snapshot_sha})
}
#[derive(Resource)]
struct AutoProof{slot:PathBuf,size:&'static str,started:Instant,driver:Driver,finished:bool,
    reported:Option<GateSnapshot>,last_report:Duration,failure:Option<String>,cover:CoverWitness,final_art:bool,art_frames:u8,art_captures:u8,save_mode:SaveMode,create:Option<SaveCreate>,restore:Option<RestoreEvidence>}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct GateSnapshot{
    phase:&'static str,epoch:bool,active_slot:bool,art_loaded:bool,home:bool,
    loading_blocked:bool,loading_pending:bool,cover_submitted:bool,
    busy:bool,play:bool,station_pending:bool,history:bool,snow:bool,objects:bool,
    foot:bool,parked:bool,stream:bool,center:bool,spawn_assets:bool,cover:CoverView,world_camera:bool,ready_owner:bool,
}
pub(crate) fn note_failure(world:&mut World,phase:&'static str,error:&str){
    if let Some(mut p)=world.get_resource_mut::<AutoProof>(){
        if p.failure.is_none(){p.failure=Some(format!("{phase}: {error}"));}
        eprintln!("WORLD_STATION_AUTOPROOF NATIVE_ERROR phase={phase} error={error:?}");
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum ArtStage{Canonical,HistoricalFaa,FinalDbcee}
fn artwork_stage(art:Option<&str>,final_art:Option<&str>)->Result<ArtStage,&'static str>{
    match (art,final_art){
        (None,None)=>Ok(ArtStage::Canonical),
        (Some("1"),None)=>Ok(ArtStage::HistoricalFaa),
        (None,Some("1"))=>Ok(ArtStage::FinalDbcee),
        _=>Err("invalid or competing explicit native Station artwork stage selection"),
    }
}
fn stage_env(key:&str)->Result<Option<String>,String>{
    match std::env::var(key){
        Ok(value)=>Ok(Some(value)),
        Err(std::env::VarError::NotPresent)=>Ok(None),
        _=>Err("invalid native Station artwork stage selection".into()),
    }
}
pub(crate) fn requested()->bool{std::env::var(FLAG).as_deref()==Ok("1")}
fn absent(path:&Path)->bool{matches!(std::fs::symlink_metadata(path),Err(e) if e.kind()==std::io::ErrorKind::NotFound)}
fn stage_file(root:&Path,rel:&str,bytes:u64,fnv:u64)->Result<(),String>{
    let p=root.join(rel);let meta=std::fs::symlink_metadata(&p).map_err(|e|e.to_string())?;
    if !meta.file_type().is_file()||meta.len()!=bytes{return Err(format!("invalid exact 500k test stage file: {rel}"));}
    let data=std::fs::read(&p).map_err(|e|e.to_string())?;
    if data.len() as u64!=bytes||super::qa::fnv(&data)!=fnv{return Err(format!("drift in exact 500k test stage: {rel}"));}
    Ok(())
}
pub(crate) fn install(app:&mut App,root:&Path,slot:&Path,size:&'static str)->Result<(),String>{
    let mode=save_mode(stage_env(SAVE_CREATE_FLAG)?.as_deref(),stage_env(SAVE_RESTORE_FLAG)?.as_deref())?;
    if !requested(){if mode!=SaveMode::None{return Err("native save proof requires explicit startup autoproof".into());}return Ok(());}
    if !super::qa::enabled()||std::env::var("FOREST_SESSION_NETWORK_SCOPE").as_deref()!=Ok("local")
        ||std::env::var("FOREST_PLANET_SIZE").as_deref()!=Ok(size)||!matches!(size,"small"|"medium"|"large"){
        return Err("native startup proof requires exact local V2/Solo QA selection".into());}
    if slot.file_name().and_then(|v|v.to_str())!=Some(SLOT_NAME)||(mode!=SaveMode::Restore&&!absent(slot))
        ||slot.parent().and_then(|p|p.canonicalize().ok())!=std::env::current_dir().ok().and_then(|p|p.canonicalize().ok()){
        return Err("native startup/save proof requires exact dedicated private V2 slot".into());}
    if !root.file_name().and_then(|v|v.to_str()).is_some_and(|v|v.contains("500k")){
        return Err("native startup proof requires dedicated verified 500k asset stage".into());}
    // Actual independently verified complete caf14a85 984-row original
    // stage, including all 48 missing Bevy UI/font and 3 original life WAV references in the failed
    // historical 821-row run. Never admit that incomplete stage for proof.
    // Launcher verifies all SHA256s; existing native banks/activation still
    // run the actual underlying source and physical admission gates.
    // The later native-only faa08e4e artwork extension is separately
    // verified, never a release package or a fallback for either profile.
    // It adds exactly the original self-contained loading Winterwald mesh.
    let art_profile=artwork_stage(stage_env(ART_STAGE_FLAG)?.as_deref(),stage_env(FINAL_ART_STAGE_FLAG)?.as_deref())?;
    if mode!=SaveMode::None&&art_profile!=ArtStage::FinalDbcee{return Err("save proof requires exact final artwork QA stage".into());}
    let restore=if mode==SaveMode::Restore{Some(restore_evidence(slot)?)}else{
        if stage_env(SAVE_CHECKPOINT_SHA)?.is_some()||stage_env(SAVE_SNAPSHOT_SHA)?.is_some(){return Err("unexpected cold restore pins".into());}
        if mode==SaveMode::Create&&!absent(&snapshot_path(slot)?){return Err("save proof evidence already exists".into());}None};
    match art_profile{
        ArtStage::HistoricalFaa=>{
            stage_file(root,"forest/asset-manifest.json",376419,0x566a34c8b03fcc6c)?;
            stage_file(root,".fleet-500k-preflight.json",349,0x71a41e2dd9fde5c6)?;
            stage_file(root,"ui/winterwald.glb",4977952,0xfa3f3d9c5a0215a1)?;
        },
        ArtStage::FinalDbcee=>{
            stage_file(root,"forest/asset-manifest.json",376419,0x3b996f4067d7561a)?;
            stage_file(root,".fleet-500k-preflight.json",349,0x73325ff5197a3bca)?;
            stage_file(root,"ui/winterwald.glb",7158920,0x32fcdf554064171f)?;
        },
        ArtStage::Canonical=>{
            stage_file(root,"forest/asset-manifest.json",375949,0x94c85a5734d60a6b)?;
            stage_file(root,".fleet-500k-preflight.json",349,0xb4a47bb34f60805c)?;
        },
    }
    stage_file(root,"balancing.toml",34510,0xd1b0388ad420e41d)?;
    let economy=ForestEconomy::load_for_extended(root,true)?;
    if economy.sandbox()||economy.persistence_terms().0.to_bits()!=500_000f64.to_bits(){
        return Err("native startup proof requires actual non-Sandbox 500k frozen test economy".into());}
    app.insert_resource(AutoProof{slot:slot.to_owned(),size,started:Instant::now(),driver:Driver::default(),finished:false,reported:None,last_report:Duration::ZERO,failure:None,cover:CoverWitness::default(),final_art:art_profile==ArtStage::FinalDbcee&&mode==SaveMode::None,art_frames:0,art_captures:0,save_mode:mode,create:None,restore});
    // The existing visible, real camera/body publication runs first. No
    // changing Window.focused, visibility, time strategy or render settings.
    app.add_systems(PostUpdate,step.after(crate::native_book::NativeBookVisibilityReady).after(cozy_menu::loading::Paint));
    Ok(())
}
// Optional unedited GPU screenshot of the real final artwork, without
// prolonging the cover, requesting a checkpoint, or changing the gate.
fn final_art_camera_ready(world:&mut World)->bool{
    let mut views=world.query::<(&Name,&Camera)>();
    let mut found=views.iter(world).filter(|(name,_)|name.as_str()=="Fieldbook miniature");
    if !found.next().is_some_and(|(_,camera)|camera.is_active)||found.next().is_some(){return false;}
    let mut models=world.query::<(&Name,&Mesh3d)>();
    let mut found=models.iter(world).filter(|(name,_)|name.as_str()=="Winterwald");
    let Some((_,mesh))=found.next()else{return false;};
    if found.next().is_some(){return false;}
    let Some(server)=world.get_resource::<AssetServer>()else{return false;};
    server.get_path(mesh.id()).is_some_and(|p|p.path()==Path::new("ui/winterwald.glb"))
        &&server.is_loaded_with_dependencies(mesh.id())
        &&world.get_resource::<Assets<Mesh>>().is_some_and(|m|m.contains(mesh.id()))
}
fn maybe_capture_final_art(world:&mut World,cover:CoverView,receipt:bool,spawn_assets:bool,slot:&Path){
    if !world.resource::<AutoProof>().final_art{return;}
    let ready=cover==CoverView::Opaque&&receipt&&final_art_camera_ready(world);
    let capture={let mut p=world.resource_mut::<AutoProof>();
        p.art_frames=if ready{p.art_frames.saturating_add(1)}else{0};
        // Observe two actual opaque artwork frames before the first capture;
        // then prefer the last still-opaque, real spawn-assets-ready frame.
        if p.art_frames>=2&&(p.art_captures==0||(p.art_captures==1&&spawn_assets)){
            p.art_captures+=1;Some(p.art_captures)
        }else{None}};
    let Some(number)=capture else{return;};
    let Some(parent)=slot.parent()else{return;};
    let path=parent.join(format!("loading-final-{number:02}.png"));
    if !absent(&path){eprintln!("WORLD_STATION_AUTOPROOF ART_CAPTURE_SKIPPED reason=path_exists path={path:?}");return;}
    println!("WORLD_STATION_AUTOPROOF ART_CAPTURE_REQUEST number={number} current_spawn_assets={spawn_assets} path={path:?}");
    world.spawn(Screenshot::primary_window()).observe(move |event:On<ScreenshotCaptured>|{
        if !absent(&path){eprintln!("WORLD_STATION_AUTOPROOF ART_CAPTURE_SKIPPED reason=path_exists path={path:?}");return;}
        let(width,height)=(event.image.width(),event.image.height());
        save_to_disk(path.clone())(event);
        if let Ok(meta)=std::fs::metadata(&path){
            if meta.is_file()&&meta.len()>0{println!("WORLD_STATION_AUTOPROOF ART_CAPTURE_COMPLETE number={number} width={width} height={height} bytes={} path={path:?}",meta.len());}
        }
    });
}
fn save_fail(world:&mut World,reason:&str){
    eprintln!("WORLD_STATION_SAVE_PROOF FAIL reason={reason:?}");
    world.resource_mut::<AutoProof>().finished=true;world.write_message(AppExit::error());
}
fn save_create_step(world:&mut World,slot:&Path,size:&str)->Result<(),String>{
    let p=world.resource::<AutoProof>();let phase=p.create.as_ref().expect("actual save proof phase").phase;
    if Instant::now()>=p.create.as_ref().unwrap().deadline{return Err(format!("actual save proof deadline at {phase:?}"));}
    if p.failure.is_some()||world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.fatal_visual||p.bridge.fault().is_some()){return Err("actual save proof owner/render fault".into());}
    let page=world.get_resource::<FieldState>().filter(|v|!v.is_hidden()).map(|v|v.page);
    let access=world.get_resource::<ForestBookAccess>();
    let can_save=page==Some(cozy_menu::Page::Pause)&&access.is_some_and(|a|a.can_save&&!a.busy);
    match phase{
        SavePhase::WaitPause=>{
            if !absent(slot){return Err("private checkpoint appeared before actual Save intent".into());}
            if !can_save||!crate::native_book::autoproof_current_owned(world,slot,size,false){return Ok(());}
            let before=SaveSnapshot::current(world)?;
            if before.source!=0||f64::from_bits(before.area)!=0.||f64::from_bits(before.earned_area)!=0.{return Err("fresh save proof unexpectedly carries prior heat/credit".into());}
            println!("WORLD_STATION_SAVE_PROOF PAUSE_READY source={} area={} balance={}",before.source,f64::from_bits(before.area),f64::from_bits(before.balance));
            println!("WORLD_STATION_SAVE_PROOF SAVED_POSE foot={:?} heading={:?} grounded={} crouched={}",before.foot,before.heading,before.grounded,before.crouched);
            let mut p=world.resource_mut::<AutoProof>();let c=p.create.as_mut().unwrap();c.before=Some(before);c.phase=SavePhase::WaitSave;c.deadline=Instant::now()+SAVE_TIMEOUT;
            world.write_message(ForestBookIntent::Save);
        },
        SavePhase::WaitSave=>{
            let Some((count,hash))=super::qa::proof_save_receipt()else{return Ok(());};
            if count!=1{return Err("duplicate or missing actual first save receipt".into());}
            if !can_save||!access.is_some_and(|a|a.can_leave)||!crate::native_book::autoproof_current_owned(world,slot,size,true){return Ok(());}
            ordinary_file(slot,64*1024*1024)?;
            if super::qa::proof_sha_file(slot).as_deref()!=Some(&hash){return Err("actual first save receipt/file differs".into());}
            let actual=SaveSnapshot::current(world)?;p.create.as_ref().unwrap().before.as_ref().ok_or("actual pre-save snapshot missing")?.same(&actual)?;
            println!("WORLD_STATION_SAVE_PROOF SAVE_CONFIRMED checkpoint_sha256={hash}");
            let mut p=world.resource_mut::<AutoProof>();let c=p.create.as_mut().unwrap();c.first_sha=Some(hash);c.phase=SavePhase::WaitLeave;c.deadline=Instant::now()+SAVE_TIMEOUT;
            world.write_message(ForestBookIntent::Leave);
        },
        SavePhase::WaitLeave=>{
            if world.contains_resource::<NativeSessionPlay>()||world.contains_resource::<global_extended_owner::ExtendedSessionOwner>()||page!=Some(cozy_menu::Page::Home)||!access.is_some_and(|a|a.can_continue&&!a.busy){return Ok(());}
            let (count,hash)=super::qa::proof_save_receipt().ok_or("actual Leave save receipt missing")?;
            if count!=2{return Err("real Leave failed to write second checkpoint receipt".into());}
            ordinary_file(slot,64*1024*1024)?;
            if super::qa::proof_sha_file(slot).as_deref()!=Some(&hash){return Err("actual final Leave receipt/file differs".into());}
            let c=p.create.as_ref().unwrap();let before=c.before.as_ref().ok_or("actual pre-save snapshot missing")?;
            if c.first_sha.is_none(){return Err("actual first save receipt missing".into());}
            let bytes=postcard::to_stdvec(before).map_err(|e|e.to_string())?;
            if bytes.len()>SNAPSHOT_MAX{return Err("diagnostic snapshot exceeds bounded size".into());}
            let path=snapshot_path(slot)?;
            let mut out=std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e|e.to_string())?;
            out.write_all(&bytes).map_err(|e|e.to_string())?;out.sync_all().map_err(|e|e.to_string())?;drop(out);
            let snapshot_sha=super::qa::proof_sha_file(&path).ok_or("actual diagnostic snapshot SHA unavailable")?;
            println!("WORLD_STATION_SAVE_PROOF CREATE_PASS scope=fresh_save_leave_no_heat size={size} seed={} profile={:016x} source={} area_bits={:016x} balance_bits={:016x} checkpoint_sha256={hash} snapshot_sha256={snapshot_sha} actual_save_receipts=2 heat_verified=false paid_fleet_verified=false",before.seed,before.profile,before.source,before.area,before.balance);
            world.resource_mut::<AutoProof>().finished=true;world.write_message(AppExit::Success);
        },
    }
    Ok(())
}
fn cold_restore_pass(world:&mut World,slot:&Path,size:&str)->Result<(),String>{
    let p=world.resource::<AutoProof>();let expected=p.restore.as_ref().ok_or("actual cold proof evidence missing")?;
    if super::qa::proof_resume_hash().as_deref()!=Some(&expected.checkpoint_sha)||super::qa::proof_sha_file(slot).as_deref()!=Some(&expected.checkpoint_sha)
        ||super::qa::proof_sha_file(&snapshot_path(slot)?).as_deref()!=Some(&expected.snapshot_sha){return Err("actual native Continue did not read the pinned unmodified checkpoint".into());}
    let actual=SaveSnapshot::current(world)?;
    let (distance,dot)=expected.snapshot.pose_delta(&actual);
    println!("WORLD_STATION_SAVE_PROOF RESTORE_DIAGNOSTIC canonical_state_equal={} saved_foot={:?} restored_foot={:?} saved_heading={:?} restored_heading={:?} distance_m={} heading_dot={} saved_grounded={} restored_grounded={} saved_crouched={} restored_crouched={} position_limit_m=0.02 heading_dot_min=0.99999",
        expected.snapshot.canonical_matches(&actual),expected.snapshot.foot,actual.foot,expected.snapshot.heading,actual.heading,distance,dot,
        expected.snapshot.grounded,actual.grounded,expected.snapshot.crouched,actual.crouched);
    expected.snapshot.same(&actual)?;
    println!("WORLD_STATION_SAVE_PROOF RESTORE_PASS scope=cold_continue_no_heat size={size} seed={} profile={:016x} source={} area_bits={:016x} balance_bits={:016x} checkpoint_sha256={} snapshot_sha256={} actual_continue=true frost_story_wallet_position_match=true heat_verified=false paid_fleet_verified=false",actual.seed,actual.profile,actual.source,actual.area,actual.balance,expected.checkpoint_sha,expected.snapshot_sha);
    world.resource_mut::<AutoProof>().finished=true;world.write_message(AppExit::Success);Ok(())
}
fn step(world:&mut World){
    let p=world.resource::<AutoProof>();
    if p.finished{return;}
    let elapsed=p.started.elapsed();let slot=p.slot.clone();let size=p.size;let mode=p.save_mode;
    if p.create.is_some(){if let Err(error)=save_create_step(world,&slot,size){save_fail(world,&error);}return;}
    let access=world.get_resource::<ForestBookAccess>();
    let home=world.get_resource::<FieldState>().is_some_and(|v|!v.is_hidden()&&matches!(v.page,cozy_menu::Page::Home|cozy_menu::Page::NewWorld));
    let loading=world.get_resource::<cozy_menu::loading::LoadingScreen>();
    let blocked=loading.is_some_and(|v|v.blocks_input());
    let pending=loading.is_some_and(|v|v.pending());
    let cover_epoch=loading.and_then(|v|v.epoch());
    let covered=loading.is_some_and(|v|cover_epoch.is_some_and(|id|v.cover_submitted(id)));
    let art_loaded=world.get_resource::<cozy_menu::Art>().zip(world.get_resource::<AssetServer>()).is_some_and(|(a,s)|a.loaded(s));
    let play=world.get_resource::<NativeSessionPlay>();
    let ready_access=if mode==SaveMode::Restore{world.get_resource::<FieldState>().is_some_and(|s|s.page==cozy_menu::Page::Home)
        &&access.is_some_and(|a|a.can_continue&&a.continue_choice.is_none()&&!a.fresh_solo.ready()&&!a.busy)}else{access.is_some_and(|a|a.fresh_solo.ready()&&!a.busy&&!a.can_continue)};
    let ready_to_start=play.is_none()&&home&&!blocked&&art_loaded&&ready_access;
    let progress=play.is_some()||blocked||access.is_some_and(|a|a.busy);
    let native_fault=play.is_some_and(|v|v.fatal_visual||v.bridge.fault().is_some())
        ||world.get_resource::<global_extended_owner::ExtendedSessionOwner>().is_some_and(|v|v.fault().is_some());
    let slot_present=mode!=SaveMode::Restore&&!absent(&slot);
    if mode==SaveMode::Restore&&ordinary_file(&slot,64*1024*1024).is_err(){save_fail(world,"actual private cold slot disappeared or redirected");return;}
    let spawn_read=play.map(|p|crate::native_loading::native_spawn_scene_assets(world,p));
    let spawn_assets=spawn_read.as_ref().is_some_and(|r|matches!(r,Ok(true)));
    let play_present=play.is_some();
    let cover=actual_cover(world);
    let world_camera={
        let mut cameras=world.query_filtered::<(&Camera,Option<&RenderLayers>),With<GlobalCamera>>();
        cameras.single(world).is_ok_and(|(c,l)|c.is_active&&l.is_none_or(|l|l.intersects(&RenderLayers::layer(0))))
    }&&{
        let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();
        windows.single(world).is_ok_and(|w|w.visible)
    };
    maybe_capture_final_art(world,cover,covered,spawn_assets,&slot);
    let ready_owner=!blocked&&spawn_assets&&world_camera&&world.get_resource::<FieldState>().is_some_and(FieldState::is_hidden)
        &&if mode==SaveMode::Restore{crate::native_book::autoproof_current_owned(world,&slot,size,true)}else{crate::native_book::autoproof_current(world,&slot,size)};
    let (phase,epoch,active_slot)=crate::native_book::autoproof_phase(world);
    let play=world.get_resource::<NativeSessionPlay>();
    let gates=GateSnapshot{phase,epoch,active_slot,art_loaded,home,loading_blocked:blocked,loading_pending:pending,cover_submitted:covered,
        busy:world.get_resource::<ForestBookAccess>().is_some_and(|v|v.busy),play:play.is_some(),
        station_pending:play.is_some_and(|v|v.bridge.station_solo_pending()),history:play.is_some_and(|v|v.history_ready),
        snow:play.is_some_and(|v|v.snow_ready),objects:play.is_some_and(|v|v.object_stamp.is_some()),
        foot:play.is_some_and(|v|v.normal_foot_ready.is_some()),parked:play.is_some_and(|v|v.normal_station_parked.is_some()),
        stream:world.get_resource::<GlobalStreamRender>().is_some_and(|v|v.observers_ready()),
        center:world.get_resource::<WorldView>().is_some_and(|v|v.center.is_some()),spawn_assets,cover,world_camera,ready_owner};
    let decision={
        let mut p=world.resource_mut::<AutoProof>();
        let since=elapsed.saturating_sub(p.last_report);
        let phase_changed=p.reported.is_none_or(|old|old.phase!=gates.phase||old.loading_pending!=gates.loading_pending||old.cover_submitted!=gates.cover_submitted||old.cover!=gates.cover);
        if phase_changed||(p.reported!=Some(gates)&&since>=Duration::from_secs(1))||since>=Duration::from_secs(15){
            println!("WORLD_STATION_AUTOPROOF PROGRESS size={size} elapsed_ms={} gates={gates:?}",elapsed.as_millis());
            p.reported=Some(gates);p.last_report=elapsed;
        }
        let failed=p.failure.is_some();
        let terminal=blocked&&!pending;
        let asked=p.driver.asked;
        match p.cover.observe(asked,cover_epoch,blocked,covered,play_present,cover,spawn_assets,world_camera){
            Err(reason)=>Decision::Fail(reason),
            Ok(())=>{let verified_reveal=p.cover.revealed;
                p.driver.observe(elapsed,ready_to_start,progress,ready_owner&&verified_reveal,native_fault||failed,slot_present,terminal)}
        }
    };
    match decision{
        Decision::Wait=>{},
        Decision::Start=>{
            println!("WORLD_STATION_AUTOPROOF START size={size} actual_fieldbook_intent=true");
            if mode==SaveMode::Restore{println!("WORLD_STATION_SAVE_PROOF CONTINUE_INTENT actual_fieldbook_intent=true");world.write_message(ForestBookIntent::Continue);}else{world.write_message(FieldIntent::StartSolo);}
        }
        Decision::Pass=>{
            if mode==SaveMode::Create{
                world.resource_mut::<AutoProof>().create=Some(SaveCreate{phase:SavePhase::WaitPause,deadline:Instant::now()+SAVE_TIMEOUT,before:None,first_sha:None});
                world.write_message(ForestBookIntent::Pause);return;
            }
            if mode==SaveMode::Restore{if let Err(error)=cold_restore_pass(world,&slot,size){save_fail(world,&error);}return;}
            let play=world.resource::<NativeSessionPlay>();
            let profile=play.bridge.profile();
            let id=play.bridge.station_solo_world().expect("verified actual native Solo owner");
            println!("WORLD_STATION_AUTOPROOF PASS scope=fresh_start_only size={size} seed={} profile={:016x} elapsed_ms={} stable_frames=3 actual_opaque_cover_submitted=true local_spawn_assets_current=true reveal_verified=true save_created=false paid_fleet_verified=false",
                profile.identity().seed,id.profile,elapsed.as_millis());
            world.resource_mut::<AutoProof>().finished=true;
            world.write_message(AppExit::Success);
        }
        Decision::Fail(reason)=>{
            if let Some(Err(error))=spawn_read{eprintln!("WORLD_STATION_AUTOPROOF SPAWN_ASSET_ERROR detail={error:?}");}
            eprintln!("WORLD_STATION_AUTOPROOF FAIL size={size} reason={reason} elapsed_ms={}",elapsed.as_millis());
            world.resource_mut::<AutoProof>().finished=true;
            world.write_message(AppExit::error());
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn t(s:u64)->Duration{Duration::from_secs(s)}
    #[test]fn save_mode_is_explicit_and_never_uses_user_preview(){
        assert_eq!(save_mode(None,None),Ok(SaveMode::None));
        assert_eq!(save_mode(Some("1"),None),Ok(SaveMode::Create));
        assert_eq!(save_mode(None,Some("1")),Ok(SaveMode::Restore));
        for (create,restore) in [(Some("1"),Some("1")),(Some("0"),None),(None,Some("2"))]{assert!(save_mode(create,restore).is_err());}
        assert!(exact_sha(&"a".repeat(64)));assert!(!exact_sha(&"A".repeat(64)));assert!(!exact_sha("abc"));
    }
    fn save_fixture()->SaveSnapshot{SaveSnapshot{seed:42,profile:7,epoch:1,recipe:vec![1],balance:500000f64.to_bits(),area:0,earned_area:0,spent:0,source:0,selected:0,tools:vec![true,false],frost:vec![2],story:vec![3],object_marks:Vec::new(),foot:[1.,2.,3.],heading:[1.,0.,0.],grounded:true,crouched:false}}
    #[test]fn cold_snapshot_rejects_wallet_frost_story_source_and_body_changes(){
        let before=save_fixture();assert_eq!(before.same(&before),Ok(()));
        let mut next=before.clone();next.balance=1;assert!(before.same(&next).is_err());
        let mut next=before.clone();next.area=1;assert!(before.same(&next).is_err());
        let mut next=before.clone();next.source=1;assert!(before.same(&next).is_err());
        let mut next=before.clone();next.story.push(1);assert!(before.same(&next).is_err());
        let mut next=before.clone();next.frost.push(1);assert!(before.same(&next).is_err());
        let mut next=before.clone();next.profile=8;assert!(before.same(&next).is_err());
        let mut next=before.clone();next.foot[0]+=0.021;assert!(before.same(&next).is_err());
        let mut next=before.clone();next.foot[0]+=0.001;assert_eq!(before.same(&next),Ok(()));
        let mut next=before.clone();next.heading=[0.,1.,0.];assert!(before.same(&next).is_err());
    }
    #[test]fn canonical_equality_is_not_pose_acceptance(){
        let before=save_fixture();let mut changed=before.clone();changed.foot[0]+=10.;
        assert!(before.canonical_matches(&changed));assert_eq!(before.pose_delta(&changed),(10.,1.));
        assert!(before.same(&changed).is_err());
        changed.frost.push(1);assert!(!before.canonical_matches(&changed));
    }
    #[test]fn final_art_stage_is_explicit_and_never_uses_historical_pins(){
        assert_eq!(artwork_stage(None,None),Ok(ArtStage::Canonical));
        assert_eq!(artwork_stage(Some("1"),None),Ok(ArtStage::HistoricalFaa));
        assert_eq!(artwork_stage(None,Some("1")),Ok(ArtStage::FinalDbcee));
        for (old,new) in [(Some("1"),Some("1")),(Some("0"),None),(None,Some("2")),(Some("0"),Some("1")),(None,Some(""))]{
            assert!(artwork_stage(old,new).is_err());
        }
    }
    #[test]fn cover_requires_actual_receipt_before_any_partial_reveal(){
        let mut c=CoverWitness::default();
        assert_eq!(c.observe(false,None,false,false,false,CoverView::Off,false,false),Ok(()));
        assert_eq!(c.observe(true,Some(7),true,false,false,CoverView::Opaque,false,false),Ok(()));
        assert_eq!(c.observe(true,Some(7),true,false,true,CoverView::Revealing,true,true),Err("scene exposed without an actual submitted opaque cover"));
        assert!(!c.revealed);
    }
    #[test]fn partial_or_complete_exposure_with_late_scene_is_a_failure(){
        for (blocked,view) in [(true,CoverView::Revealing),(false,CoverView::Off)]{
            let mut c=CoverWitness::default();
            assert_eq!(c.observe(true,Some(7),true,true,true,CoverView::Opaque,false,false),Ok(()));
            assert_eq!(c.observe(true,blocked.then_some(7),blocked,blocked,true,view,false,true),Err("scene exposed before actual local spawn assets ready"));
            assert!(!c.revealed);
        }
    }
    #[test]fn successful_reveal_requires_camera_and_no_late_asset_regression(){
        let mut c=CoverWitness::default();
        assert_eq!(c.observe(true,Some(7),true,true,true,CoverView::Opaque,false,false),Ok(()));
        assert_eq!(c.observe(true,Some(7),true,true,true,CoverView::Revealing,true,false),Err("scene exposed without current world camera"));
        assert_eq!(c.observe(true,Some(7),true,true,true,CoverView::Revealing,true,true),Ok(()));
        assert!(c.revealed);
        assert_eq!(c.observe(true,None,false,false,true,CoverView::Off,true,true),Ok(()));
        assert_eq!(c.observe(true,None,false,false,true,CoverView::Off,false,true),Err("scene exposed before actual local spawn assets ready"));
    }
    #[test]fn rejects_changed_epoch_missing_camera_and_old_receipt(){
        let mut c=CoverWitness::default();
        assert_eq!(c.observe(true,Some(7),true,true,true,CoverView::Opaque,false,false),Ok(()));
        assert_eq!(c.observe(true,Some(8),true,true,true,CoverView::Opaque,true,true),Err("actual loading cover epoch changed during startup"));
        assert_eq!(c.observe(true,Some(7),true,true,true,CoverView::Missing,true,true),Err("actual loading cover camera missing while blocked"));
        assert_eq!(c.observe(true,None,false,true,true,CoverView::Off,true,true),Err("actual loading cover receipt has no current epoch"));
    }
    #[test]fn exactly_one_start_and_three_current_frames(){
        let mut d=Driver::default();
        assert_eq!(d.observe(t(1),true,false,false,false,false,false),Decision::Start);
        assert_eq!(d.observe(t(2),true,false,false,false,false,false),Decision::Wait);
        assert_eq!(d.observe(t(3),false,true,true,false,false,false),Decision::Wait);
        assert_eq!(d.observe(t(4),false,true,false,false,false,false),Decision::Wait);
        assert_eq!(d.observe(t(5),false,true,true,false,false,false),Decision::Wait);
        assert_eq!(d.observe(t(6),false,true,true,false,false,false),Decision::Wait);
        assert_eq!(d.observe(t(7),false,true,true,false,false,false),Decision::Pass);
    }
    #[test]fn detects_terminal_loading_and_unaccepted_intent_before_total_deadline(){
        let mut d=Driver::default();
        assert_eq!(d.observe(t(1),true,false,false,false,false,false),Decision::Start);
        assert_eq!(d.observe(t(3),false,true,false,false,false,true),Decision::Fail("actual loading presentation failed"));
        let mut d=Driver::default();
        assert_eq!(d.observe(t(1),true,false,false,false,false,false),Decision::Start);
        assert_eq!(d.observe(t(16),true,false,false,false,false,false),Decision::Fail("actual start intent was not accepted"));
    }
    #[test]fn no_forged_start_or_false_success(){
        let mut d=Driver::default();
        assert_eq!(d.observe(t(1),false,true,true,false,false,false),Decision::Wait);
        assert_eq!(d.observe(t(120),false,false,false,false,false,false),Decision::Fail("native fresh access deadline"));
        let mut d=Driver::default();
        assert_eq!(d.observe(t(1),true,false,false,false,true,false),Decision::Fail("private checkpoint unexpectedly appeared"));
        assert_eq!(d.observe(t(1),true,false,false,true,false,false),Decision::Fail("actual native owner/render fault"));
        assert_eq!(d.observe(t(1),true,false,false,false,false,false),Decision::Start);
        assert_eq!(d.observe(t(2),false,true,false,false,false,false),Decision::Wait);
        assert_eq!(d.observe(t(3),true,false,false,false,false,false),Decision::Fail("actual startup returned to fresh Home without release"));
        assert_eq!(d.observe(t(420),false,true,true,false,false,false),Decision::Fail("native startup deadline"));
    }
}
