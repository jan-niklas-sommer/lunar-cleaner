//! Internal film controller. No access to wallet, world writes, saves or network internals.
//! Entrypoint chooses a disposable slot with the same Fieldbook intents as the UI.
use crate::*;
use bevy::{winit::WinitSettings,window::WindowResolution};
use cozy_menu::{FieldIntent, FieldState, ForestBookAccess, ForestBookIntent, Page};
mod earn;
mod duo;
mod home;
mod rail;
mod lake;
mod traufe;

fn parameter(k:&str, fallback:&str)->String{
    std::env::var(format!("FILM_{k}")).unwrap_or_else(|_|fallback.to_string())
}
fn number(k:&str,default:u64)->u64{parameter(k,&default.to_string()).parse().expect("numeric film parameter")}

#[derive(Resource)]
struct Film{
    dir:PathBuf,mode:String,frame:u64,ready:u64,attempted:bool,done:Option<u64>,
    every:u64,save:u8,hide:bool,from:u64,until:u64,maximum:u64,started:bool,previous:String
}
pub(super) fn install(app:&mut App){
    let out=PathBuf::from(std::env::var_os("FILM_DIR").expect("private capture directory"));
    let mode=parameter("MODE","tour");
    let width=number("WIDTH",1920) as u32;
    let height=number("HEIGHT",1080) as u32;
    let fps=number("FPS",30);
    assert!((5..=60).contains(&fps)&&out.is_absolute()&&out.is_dir());
    let world=app.world_mut();
    let mut win=world.query_filtered::<&mut Window,With<PrimaryWindow>>().single_mut(world).unwrap();
    win.resolution=WindowResolution::new(width,height).with_scale_factor_override(1.);
    win.present_mode=PresentMode::AutoNoVsync;
    win.visible=false;
    // The local garage take uses Bevy keyboard events inside its own invisible window.
    // Set the initial input focus on this Window only. Never request desktop focus.
    win.focused=mode=="fleet" || (mode=="host" && parameter("DUO_FIRESTEEL","0")=="1");
    app.insert_resource(WinitSettings::continuous())
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1./fps as f64)))
        .insert_resource(Film{dir:out,mode,frame:0,ready:0,attempted:false,done:None,every:number("EVERY",60),
            save:0,hide:parameter("HUD","on")=="off",from:number("FIRST",0),until:number("LAST",u64::MAX),maximum:number("MAX",900),started:false,previous:String::new()})
        .add_systems(Update,drive.after(native_session_input).before(native_session_dispatch))
        .add_systems(PostUpdate,frame_ui.before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate))
        .add_systems(PostUpdate,rail::camera.before(bevy::transform::TransformSystems::Propagate))
        .add_systems(Last,collect);
    println!("CAMERA CONFIG {width} {height} {fps}");
}
fn frame_ui(film:Res<Film>,mut ui:Query<&mut Visibility,(With<Node>,Without<ChildOf>)>,book:Option<Res<FieldState>>){
    if film.hide && book.as_ref().is_none_or(|b|b.is_hidden()){
        for mut root in &mut ui { if *root!=Visibility::Hidden{*root=Visibility::Hidden;} }
    }
}
fn drive(world:&mut World){
    world.resource_scope(|world,mut film:Mut<Film>|{
        if film.done.is_some(){return;}
        let clock=film.frame;
        let mode=film.mode.as_str();
        let state=world.get_resource::<FieldState>();
        let access=world.get_resource::<ForestBookAccess>().copied().unwrap_or_default();
        let hidden=state.is_some_and(|s|s.is_hidden());
        let page=state.map(|s|s.page).unwrap_or_default();
        if let Some(state)=state {
            let brief=format!("{page:?} hidden={hidden} busy={} hint={}",access.busy,
                if matches!(mode,"host"|"guest"){"[private]"}else{state.notice.as_str()});
            if film.previous!=brief{
                println!("CAMERA BOOK {clock} {brief}");film.previous=brief;
            }
        }
        let mode=film.mode.clone();
        let mode=mode.as_str();
        if !world.contains_resource::<NativeSessionPlay>(){
            if clock>=50&&!film.attempted&&!access.busy&&!hidden && world.contains_resource::<FieldState>(){
                if parameter("CONTINUE","0")=="1" && access.can_continue {
                    world.write_message(ForestBookIntent::Continue);
                }else if mode=="host" {
                    if page!=Page::Host{world.resource_mut::<FieldState>().present(Page::Host,"");return;}
                    if !access.fresh_host.ready(){return;}
                    world.write_message(FieldIntent::Host{port:0});
                }else if mode=="guest" {
                    let Ok(path)=std::env::var("FILM_JOIN") else{return;};
                    if page!=Page::Invite{world.resource_mut::<FieldState>().present(Page::Invite,"");return;}
                    world.write_message(ForestBookIntent::JoinPrivateFile{path});
                }
                else{
                    if !access.fresh_solo.ready(){if clock%120==0{println!("CAMERA SLOT {:?}",access.fresh_solo);}return;}
                    world.write_message(FieldIntent::StartSolo);
                }
                film.attempted=true;println!("CAMERA BOOT {clock}");
            }
            return;
        }
        if world.resource::<NativeSessionPlay>().fatal_visual{
            if !matches!(mode,"host"|"guest"){println!("CAMERA BLOCK {clock} {}",world.resource::<NativeSessionPlay>().status);}
            film.done=Some(clock);return;
        }
        if film.dir.join("save").is_file()&&film.save==0&&hidden{film.save=1;}
        match film.save{
            1 if hidden=>{world.write_message(ForestBookIntent::Pause);film.save=2;return;}
            2 if page==Page::Pause&&!hidden&&!access.busy&&access.can_save=>{world.write_message(ForestBookIntent::Save);film.save=3;return;}
            3 if page==Page::Pause&&!hidden&&!access.busy=>{world.write_message(FieldIntent::Resume);film.save=4;return;}
            1..=3=>return,
            _=>{}
        }
        let play=world.resource::<NativeSessionPlay>();
        let active=play.queued.as_ref().is_some_and(|(f,_)|!f.simulation_paused)&&hidden&&!access.busy;
        if active{
            film.ready+=1;
            if !film.started{
                println!("CAMERA START {clock}");
                film.started=true;
            }
        }
        if !film.started{return;}
        if active{
            rail::set(world,&film);
            traufe::scan(world,film.ready);
            if mode.starts_with("lake-") { lake::step(world, film.ready, mode); return; }
            if mode=="rail"||film.ready<=number("APPROACH",0){
                rail::act(world,film.ready);return;
            }
        }
        if matches!(mode,"host"|"guest"){duo::step(world,clock,mode);}
        if matches!(mode,"host"|"guest") && parameter("AT_CABIN","0")=="1" {
            let flag=PathBuf::from(parameter("SYNC",".")).join(format!("duo-{mode}-004.cue"));
            if !flag.is_file() && let Some((frame,_))=world.resource_mut::<NativeSessionPlay>().queued.as_mut(){frame.local.heat_held=false;}
        }
        if matches!(mode,"earn"|"robots"|"fleet"){earn::step(world,clock,mode);}
        if mode=="tour"&&active{
            let mut session=world.resource_mut::<NativeSessionPlay>();
            let old_pitch=session.bridge.runtime().movement().pitch();
            let t=film.ready;
            let pitch=if t<120{-0.2}else{-1.3};
            if let Some((frame,_))=session.queued.as_mut(){
                if !frame.simulation_paused && !frame.local.shop_open{
                    frame.local=RuntimeInput{movement:MovementInput{
                        pitch_rad:(pitch-old_pitch).clamp(-0.02,0.02),
                        right:if t>255{0.22}else{0.},
                        ..default()},heat_held:t>204,controls_enabled:true,..default()};
                }
            }
        }
    })
}
fn collect(world:&mut World){
    world.resource_scope(|world,mut film:Mut<Film>|{
        let at=film.frame;
        let t=film.ready;
        film.frame+=1;
        if let Some(end)=film.done{
            if at>=end+24{println!("CAMERA END {at} {t}");world.write_message(AppExit::Success);}
            return;
        }
        if at>=film.maximum || (at%5==0&&film.dir.join("stop").is_file()){
            film.done=Some(at);return;
        }
        let force=at%5==0&&film.dir.join("snap").is_file();
        let take=force || (film.every>0&&at>=film.from&&at<=film.until&&at%film.every==0);
        if take || at%60==0 {
            let session=world.get_resource::<NativeSessionPlay>();
            if let Some(p)=session{
                if let Some(e)=p.bridge.economy(){
                    assert!(!e.sandbox(),"Marketing requested paid play only");
                    let m=p.bridge.runtime().movement();
                    println!("CAMERA RECORD {at} {t} {} {} {} {} {} {} {:.9} {:.9} {:.9} {} {:.3} {:.3} {:.3}",p.snow_ready,p.history_ready,p.fatal_visual,
                        p.bridge.fault().is_some(),p.bridge.source_sequence().unwrap_or_default(),e.selected().id,
                        e.area(),e.balance(),e.persistence_terms().2,m.crouched(),m.distance_m(),m.pitch(),world.resource::<Time>().elapsed_secs_f64());
                }
            }else if at%120==0{println!("CAMERA WAIT {at}");}
        }
        if take {
            if force{let _=std::fs::remove_file(film.dir.join("snap"));}
            let out=film.dir.join(format!("f-{at:07}.png"));
            assert!(!out.exists());
            world.spawn(Screenshot::primary_window()).observe(save_to_disk(out));
        }
    });
}

pub(super) fn requested_seed()->u64{number("SEED",42)}

pub(super) fn scout(profile:Option<&NativePlanetSelection>)->bool {
    let count=number("SCOUT",0);
    if count==0{return false;}
    let p=profile.expect("selected size");
    let start=p.seed;
    let profile=p.selected;
    let workers=number("WORKERS",6).clamp(1,12);
    std::thread::scope(|scope|{
        for worker in 0..workers{
            scope.spawn(move||{
                for offset in (worker..count).step_by(workers as usize){
                    let seed=start+offset;
                    let result=native_product::world_source_for_size(profile,seed)
                        .and_then(|w|preview_world_support::NormalHomebasePlan::place(&w.layout,&w.terrain,w.start));
                    match result{
                        Ok(yard)=>println!("SCOUT OK {seed} {:?}",yard.access_road()),
                        Err(e)=>println!("SCOUT NO {seed} {e}"),
                    }
                    if count>1 && std::env::var_os("FILM_DIR").is_some_and(|p|PathBuf::from(p).join("stop").is_file()){break;}
                }
            });
        }
    });
    true
}
pub(super) fn witness(world:&World,tick:&ControlsTick){
    let Some(film)=world.get_resource::<Film>() else{return;};
    let frame=film.frame;
    traufe::witness(tick,frame);
    match tick.session.confirmed_direct_receipts(){
        Ok(rows)=>for r in rows{
            if r.delta.newly_thawed_m2>0.0{
                println!("BILL {frame} {} {} {:?} {:.10} {:.10} {:.10}",r.sequence,r.player,r.tool_index,r.delta.newly_thawed_m2,r.paid_after_m2,r.credited_euros);
            }
        },
        Err(e)=>println!("BILL ERROR {frame} {e}"),
    }
}
