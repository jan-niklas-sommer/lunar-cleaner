 //! Developer-only actual fresh V2 Solo startup. No purchases, saves, world
 //! mutation, synthetic readiness or desktop input. Fail closed on any gate.
use super::*;
use cozy_menu::{FieldIntent,FieldState,ForestBookAccess};
use std::time::{Duration,Instant};

const FLAG:&str="FOREST_STATION_NATIVE_AUTOPROOF";
const SLOT_NAME:&str="fleet-v2.forest-globe-paged-extended-solo-checkpoint";
const READY_TIMEOUT:Duration=Duration::from_secs(120);
const TOTAL_TIMEOUT:Duration=Duration::from_secs(420);

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum Decision{Wait,Start,Pass,Fail(&'static str)}
#[derive(Default)]
struct Driver{asked:bool,progress:bool,stable:u8}
impl Driver{
    fn observe(&mut self,elapsed:Duration,ready_to_start:bool,progress:bool,ready_owner:bool,fault:bool,slot_present:bool)->Decision{
        if slot_present{return Decision::Fail("private checkpoint unexpectedly appeared");}
        if fault{return Decision::Fail("actual native owner/render fault");}
        if elapsed>=TOTAL_TIMEOUT{return Decision::Fail("native startup deadline");}
        if !self.asked{
            if elapsed>=READY_TIMEOUT{return Decision::Fail("native fresh access deadline");}
            if ready_to_start&&!progress{self.asked=true;return Decision::Start;}
        }else{
            self.progress|=progress;
            if self.progress&&!progress&&ready_to_start{return Decision::Fail("actual startup returned to fresh Home without release");}
            self.stable=if ready_owner{self.stable.saturating_add(1)}else{0};
            if self.stable>=3{return Decision::Pass;}
        }
        Decision::Wait
    }
}
#[derive(Resource)]
struct AutoProof{slot:PathBuf,size:&'static str,started:Instant,driver:Driver,finished:bool}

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
    if !requested(){return Ok(());}
    if !super::qa::enabled()||std::env::var("FOREST_SESSION_NETWORK_SCOPE").as_deref()!=Ok("local")
        ||std::env::var("FOREST_PLANET_SIZE").as_deref()!=Ok(size)||!matches!(size,"small"|"medium"|"large"){
        return Err("native startup proof requires exact local V2/Solo QA selection".into());}
    if slot.file_name().and_then(|v|v.to_str())!=Some(SLOT_NAME)||!absent(slot)
        ||slot.parent().and_then(|p|p.canonicalize().ok())!=std::env::current_dir().ok().and_then(|p|p.canonicalize().ok()){
        return Err("native startup proof requires its fresh private V2 slot in dedicated run directory".into());}
    if !root.file_name().and_then(|v|v.to_str()).is_some_and(|v|v.contains("500k")){
        return Err("native startup proof requires dedicated verified 500k asset stage".into());}
    // These are actual measured inputs of the separately verified 7613b688
    // canonical stage and the one explicit 500k test substitution. Launcher
    // independently verifies every asset SHA256; native original source
    // banks and normal activation still independently run all real checks.
    stage_file(root,"forest/asset-manifest.json",329200,0x30cb670704f53c49)?;
    stage_file(root,"balancing.toml",34510,0xd1b0388ad420e41d)?;
    stage_file(root,".fleet-500k-preflight.json",349,0xa4307f0abc2a8508)?;
    let economy=ForestEconomy::load_for_extended(root,true)?;
    if economy.sandbox()||economy.persistence_terms().0.to_bits()!=500_000f64.to_bits(){
        return Err("native startup proof requires actual non-Sandbox 500k frozen test economy".into());}
    app.insert_resource(AutoProof{slot:slot.to_owned(),size,started:Instant::now(),driver:Driver::default(),finished:false});
    // The existing visible, real camera/body publication runs first. No
    // changing Window.focused, visibility, time strategy or render settings.
    app.add_systems(PostUpdate,step.after(crate::native_book::NativeBookVisibilityReady));
    Ok(())
}
fn step(world:&mut World){
    let p=world.resource::<AutoProof>();
    if p.finished{return;}
    let elapsed=p.started.elapsed();let slot=p.slot.clone();let size=p.size;
    let access=world.get_resource::<ForestBookAccess>();
    let home=world.get_resource::<FieldState>().is_some_and(|v|!v.is_hidden()&&matches!(v.page,cozy_menu::Page::Home|cozy_menu::Page::NewWorld));
    let blocked=world.get_resource::<cozy_menu::loading::LoadingScreen>().is_some_and(|v|v.blocks_input());
    let play=world.get_resource::<NativeSessionPlay>();
    let ready_to_start=play.is_none()&&home&&!blocked&&access.is_some_and(|a|a.fresh_solo.ready()&&!a.busy&&!a.can_continue);
    let progress=play.is_some()||blocked||access.is_some_and(|a|a.busy);
    let native_fault=play.is_some_and(|v|v.fatal_visual||v.bridge.fault().is_some())
        ||world.get_resource::<global_extended_owner::ExtendedSessionOwner>().is_some_and(|v|v.fault().is_some());
    let slot_present=!absent(&slot);
    let ready_owner=!blocked&&world.get_resource::<FieldState>().is_some_and(FieldState::is_hidden)
        &&crate::native_book::autoproof_current(world,&slot,size);
    let ready_owner=ready_owner&&{
        let mut cameras=world.query_filtered::<&Camera,With<GlobalCamera>>();
        cameras.single(world).is_ok_and(|c|c.is_active)
    }&&{
        let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();
        windows.single(world).is_ok_and(|w|w.visible)
    };
    let decision=world.resource_mut::<AutoProof>().driver.observe(elapsed,ready_to_start,progress,ready_owner,native_fault,slot_present);
    match decision{
        Decision::Wait=>{},
        Decision::Start=>{
            println!("WORLD_STATION_AUTOPROOF START size={size} actual_fieldbook_intent=true");
            world.write_message(FieldIntent::StartSolo);
        }
        Decision::Pass=>{
            let play=world.resource::<NativeSessionPlay>();
            let profile=play.bridge.profile();
            let id=play.bridge.station_solo_world().expect("verified actual native Solo owner");
            println!("WORLD_STATION_AUTOPROOF PASS scope=fresh_start_only size={size} seed={} profile={:016x} elapsed_ms={} stable_frames=3 save_created=false paid_fleet_verified=false",
                profile.identity().seed,id.profile,elapsed.as_millis());
            world.resource_mut::<AutoProof>().finished=true;
            world.write_message(AppExit::Success);
        }
        Decision::Fail(reason)=>{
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
    #[test]fn exactly_one_start_and_three_current_frames(){
        let mut d=Driver::default();
        assert_eq!(d.observe(t(1),true,false,false,false,false),Decision::Start);
        assert_eq!(d.observe(t(2),true,false,false,false,false),Decision::Wait);
        assert_eq!(d.observe(t(3),false,true,true,false,false),Decision::Wait);
        assert_eq!(d.observe(t(4),false,true,false,false,false),Decision::Wait);
        assert_eq!(d.observe(t(5),false,true,true,false,false),Decision::Wait);
        assert_eq!(d.observe(t(6),false,true,true,false,false),Decision::Wait);
        assert_eq!(d.observe(t(7),false,true,true,false,false),Decision::Pass);
    }
    #[test]fn no_forged_start_or_false_success(){
        let mut d=Driver::default();
        assert_eq!(d.observe(t(1),false,true,true,false,false),Decision::Wait);
        assert_eq!(d.observe(t(120),false,false,false,false,false),Decision::Fail("native fresh access deadline"));
        let mut d=Driver::default();
        assert_eq!(d.observe(t(1),true,false,false,false,true),Decision::Fail("private checkpoint unexpectedly appeared"));
        assert_eq!(d.observe(t(1),true,false,false,true,false),Decision::Fail("actual native owner/render fault"));
        assert_eq!(d.observe(t(1),true,false,false,false,false),Decision::Start);
        assert_eq!(d.observe(t(2),false,true,false,false,false),Decision::Wait);
        assert_eq!(d.observe(t(3),true,false,false,false,false),Decision::Fail("actual startup returned to fresh Home without release"));
        assert_eq!(d.observe(t(420),false,true,true,false,false),Decision::Fail("native startup deadline"));
    }
}
