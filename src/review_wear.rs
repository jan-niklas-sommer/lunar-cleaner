//! E154 opt-in native review, never changes gameplay or cosmetic state directly.
use super::Capture;
use crate::{
    automation::{drivers::Helpers, robots::Robots},
    balancing::Balancing,
    fx::machines::MachineSupply,
    models::{
        bots::RobotModelId, early::ToolMount, registry::{ModelReady, ModelSlot},
        transport::VehicleModel,
        wear::{WearBinding, WearCache, WearMaterial, WearOwner, WearSet, FROST, HOT, WET},
    },
    session::{GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, TickHits, TickThaw, types::*},
    supply::{gas::GasFlow, placement::Buildings},
    vehicles::{drive::{CockpitView, DriveCameraSet}, fleet::{Fleet, VehicleKind}},
};
use bevy::{
    gltf::GltfMaterialName,
    input::{ButtonState, InputSystems, keyboard::{Key, KeyboardInput}, mouse::MouseButtonInput},
    mesh::MeshTag,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    transform::TransformSystems,
    window::PrimaryWindow,
};
use std::collections::HashSet;
use super::wear_gpu::{self, WearPerfReady};

/// Only the explicit, fresh isolated --solo review with a new capture path.
pub(crate) fn enabled() -> bool {
    std::env::var("EISPLANET_REVIEW_WEAR").as_deref() == Ok("1")
        && std::env::args().skip(1).eq(["--solo".to_string()])
        && std::env::var_os("EISPLANET_REVIEW_PNG")
            .is_some_and(|p| !std::path::Path::new(&p).exists())
        && std::env::var("EISPLANET_DEMO").as_deref() != Ok("1")
        && std::env::var_os("LOCALAPPDATA").is_some_and(|p| {
            let path=std::path::Path::new(&p);
            path.file_name().is_some_and(|n| n == "userdata")
        })
}

#[derive(Resource, Default)]
pub(super) struct ReviewState {
    stage: u8,
    began: f64,
    phase: &'static str,
    active_input: bool,
    input_sent: bool,
    cabin_requested: bool,
    cabin_released: bool,
    confirmed: bool,
    pub done: bool,
    perf_ready: bool,
    ready_since: Option<f64>,
}

pub(super) fn install(app: &mut App) {
    if !enabled() { return }
    app.init_resource::<ReviewState>()
        .add_systems(PreUpdate, native_input.before(InputSystems))
        .add_systems(PostUpdate, step.after(super::fixture_actions)
            .after(WearSet).after(DriveCameraSet).before(TransformSystems::Propagate));
    wear_gpu::install(app);
}

fn native_input(
    mut review: ResMut<ReviewState>,
    capture: Res<Capture>,
    windows: Query<Entity, With<PrimaryWindow>>,
    mut mouse: MessageWriter<MouseButtonInput>,
    mut keys: MessageWriter<KeyboardInput>,
) {
    let Ok(window) = windows.single() else { return };
    if capture.case=="tool:bunsenbrenner" && review.active_input!=review.input_sent {
        mouse.write(MouseButtonInput {
            button: MouseButton::Left, window,
            state: if review.active_input { ButtonState::Pressed } else { ButtonState::Released },
        });
        review.input_sent=review.active_input;
    }
    if capture.case.starts_with("vehicle:") && review.cabin_requested && !review.cabin_released {
        let pressed=!review.input_sent;
        keys.write(KeyboardInput {
            key_code: KeyCode::KeyC, logical_key: Key::Character("c".into()),
            state: if pressed { ButtonState::Pressed } else { ButtonState::Released },
            text: None, repeat: false, window,
        });
        review.input_sent=pressed;
        if !pressed { review.cabin_released=true; }
    }
}

fn queue(world:&mut World, kind:ActionKind) {
    world.resource_mut::<Outbox>().push(kind);
}

fn tool_action(world:&mut World, actor:PlayerId, frame:u32, kind:ActionKind) {
    if actor==world.resource::<LocalPlayer>().0 {
        queue(world,kind);
    } else {
        world.resource_mut::<crate::session::Inbox>().0.push(Action{
            player:actor, seq:frame.saturating_mul(4).saturating_add(2), kind,
        });
    }
}

fn mounted(world:&mut World, actor:PlayerId, key:&str)->bool {
    let mut q=world.query::<(&ToolMount,Option<&ModelReady>)>();
    if key=="atem" { return !q.iter(world).any(|(m,_)|m.player==actor); }
    q.iter(world).any(|(m,r)|m.player==actor&&m.key==key&&r.is_some())
}

fn ground_ready(world:&mut World,subject:bevy::math::DVec3)->bool {
    use crate::{planet::grid::PlanetGrid, world_origin::{MainCamera,WorldOrigin}};
    let mut q=world.query_filtered::<&Transform,With<MainCamera>>();
    let Ok(cam)=q.single(world) else {return false};
    let eye=world.resource::<WorldOrigin>().absolute(cam.translation);
    let grid=world.resource::<PlanetGrid>();
    let (a,b)=(grid.hex_at(subject),grid.hex_at(eye));
    crate::planet::view::review_near_surface_ready(world,a)
        && crate::planet::view::review_near_surface_ready(world,b)
}

fn settled(r:&mut ReviewState,ready:bool,t:f64,frame:u32)->bool{
    if !ready {r.ready_since=None;return false}
    let since=*r.ready_since.get_or_insert(t);
    frame>=480&&t-since>=1.2
}

/// Review-only exterior camera, based on the actual displayed vehicle pose.
/// Native driver's input and cockpit camera remain untouched.
fn vehicle_roof_camera(world:&mut World,id:VehicleId){
    use crate::{vehicles::drive::SmoothFleet,world_origin::{MainCamera,WorldOrigin,render_translation}};
    let Some(shown)=world.resource::<SmoothFleet>().0.get(&id).copied() else {return};
    let up=shown.up();
    let f=shown.forward;
    let right=f.cross(up).normalize_or(up.any_orthonormal_vector());
    let eye=shown.pos-f*5.7+right*4.3+up*3.8;
    let target=shown.pos+up*1.3;
    let origin=world.resource::<WorldOrigin>().0;
    let mut q=world.query_filtered::<&mut Transform,With<MainCamera>>();
    if let Ok(mut camera)=q.single_mut(world){
        *camera=Transform::from_translation(render_translation(eye,origin))
            .looking_to((target-eye).as_vec3(),up.as_vec3());
    }
}

fn ready_vehicle(world:&mut World,id:VehicleId)->bool {
    let mut q=world.query_filtered::<&VehicleModel,With<ModelReady>>();
    q.iter(world).any(|v|v.0==id)
}

fn set_stage(review:&mut ReviewState, stage:u8,t:f64) {
    review.stage=stage;
    review.began=t;
}

#[derive(Default)]
struct Observed {
    key:String,
    owner:String,
    active:bool,
    ready:bool,
    confirmed:bool,
    cockpit:bool,
    gas_flow:Vec<u32>,
    transfer:f64,
    selected:Option<WearOwner>,
    // Pipe observation covers the whole actual flow path, not one mock surface.
    pipes:bool,
}

fn tool(world:&mut World,r:&mut ReviewState,case:&str,frame:u32,t:f64)->(Observed,Option<&'static str>) {
    let actor=if case.starts_with("tool-partner:"){PlayerId::GUEST}else{world.resource::<LocalPlayer>().0};
    let Some(p)=world.resource::<Players>().get(actor) else {return (Observed::default(),None)};
    let key=p.tool.clone();
    let active=p.using_tool;
    let eye=p.pose.pos+p.pose.pos.normalize()*world.resource::<Balancing>().bewegung.augenhoehe_m;
    let aim=p.pose.look;
    let subject=p.pose.pos;
    let hit=world.resource::<TickHits>().0.iter().any(|h|h.cause==Cause::Player(actor))
        ||world.resource::<TickThaw>().0.iter().any(|h|h.cause==Cause::Player(actor)&&h.direct_m2>0.);
    let mut fq=world.query::<(&crate::heat_tools::Flame,&Visibility)>();
    let flame=crate::heat_tools::rendered_flame_active(&fq.query(world),actor);
    if active&&key=="bunsenbrenner"&&(hit||(r.stage>=7&&flame)) {r.confirmed=true;}
    let ready=mounted(world,actor,&key);
    let settled=settled(r,ready&&ground_ready(world,subject),t,frame);
    let mut mq=world.query::<(Entity,&ToolMount)>();
    let selected=mq.iter(world).find(|(_,m)|m.player==actor&&m.key==key)
        .map(|(e,_)|WearOwner::Tool(e,actor));
    let age=t-r.began;
    let mut mark=None;
    match r.stage {
        0 if settled && key=="bunsenbrenner" && !active=>{
            mark=Some("cold");set_stage(r,1,t);
        }
        1 if age>=0.85=>{r.active_input=true;r.confirmed=false;set_stage(r,2,t);}
        2 if age>=2.8 && active && r.confirmed && flame=>{
            mark=Some("sustained");set_stage(r,3,t);
        }
        3 if age>=0.22=>{r.active_input=false;set_stage(r,4,t);}
        4 if !active=>{mark=Some("release");set_stage(r,5,t);}
        5 if age>=2.8 && !active=>{mark=Some("cooled");set_stage(r,6,t);}
        6 if age>=0.35=>{r.active_input=true;r.confirmed=false;set_stage(r,7,t);}
        7 if age>=1.3 && active&&r.confirmed && flame=>{mark=Some("reheated");set_stage(r,8,t);}
        8 if age>=0.2 && active=>{
            mark=Some("switch");
            tool_action(world,actor,frame,ActionKind::SelectTool("atem".into()));
            set_stage(r,9,t);
        }
        9 if key=="atem"=>{r.active_input=false;set_stage(r,10,t);}
        10 if !active&&key=="atem"&&ready=>{
            mark=Some("switched_cold");set_stage(r,11,t);
        }
        11 if age>=0.6=>{
            tool_action(world,actor,frame,ActionKind::SelectTool("bunsenbrenner".into()));
            set_stage(r,12,t);
        }
        12 if !active&&key=="bunsenbrenner"&&ready=>{
            mark=Some("reselected_cold");set_stage(r,13,t);
        }
        13 if age>=0.6=>r.done=true,
        _=>{}
    }
    // Same validated authoritative use requests as the existing partner review;
    // ego sends actual native mouse Down/Up events.
    if actor==PlayerId::GUEST && frame>=75 {
        world.resource_mut::<crate::session::Inbox>().0.push(Action{
            player:actor,seq:frame.saturating_mul(4).saturating_add(3),
            kind:ActionKind::UseTool{active:r.active_input,from:eye,aim},
        });
    }
    (Observed{key,owner:format!("player-{}",actor.0),active,ready,
        selected,confirmed:r.confirmed,..default()},mark)
}

fn vehicle(world:&mut World,r:&mut ReviewState,frame:u32,t:f64)->(Observed,Option<&'static str>) {
    let actor=world.resource::<LocalPlayer>().0;
    let Some(id)=world.resource::<Players>().get(actor).and_then(|p|p.vehicle)else{return(Observed::default(),None)};
    let Some(v)=world.resource::<Fleet>().all.get(&id)else{return(Observed::default(),None)};
    let active=v.speed.abs()>0.05||v.working;
    let key=v.kind.key().to_string();
    let subject=v.pos;
    let ready=ready_vehicle(world,id);
    let want_cabin=std::env::var("EISPLANET_REVIEW_COCKPIT").as_deref()==Ok("1");
    let cockpit=world.resource::<CockpitView>().active;
    if !want_cabin {vehicle_roof_camera(world,id);}
    let settled=settled(r,ready&&(!want_cabin||cockpit)&&ground_ready(world,subject),t,frame);
    let age=t-r.began;
    let mut mark=None;
    if ready && want_cabin && !r.cabin_requested {r.cabin_requested=true;}
    match r.stage {
        0 if settled&&!active=>{
            mark=Some(if want_cabin{"cabin_cold"}else{"cold"});set_stage(r,1,t);
        }
        1 if age>=0.8=>set_stage(r,2,t),
        2 if active&&age>=0.5=>{
            mark=Some(if want_cabin{"cabin_driving"}else{"driving"});set_stage(r,3,t);
        }
        3 if age>=5.0&&active=>{
            mark=Some(if want_cabin{"cabin_warm_end"}else{"warm_end"});set_stage(r,4,t);
        }
        4 if age>=0.7=>r.done=true,
        _=>{}
    }
    if r.stage>=2 && r.stage<=4 {
        queue(world,ActionKind::Drive(DriveIntent{throttle:0.65,steer:0.03,..default()}));
    }
    (Observed{key,owner:format!("vehicle-{}",id.0),active,ready,cockpit,
        selected:Some(WearOwner::Vehicle(id)),..default()},mark)
}

fn network(world:&mut World,r:&mut ReviewState,frame:u32,t:f64)->(Observed,Option<&'static str>) {
    let actor=world.resource::<LocalPlayer>().0;
    let Some(id)=world.resource::<Players>().get(actor).and_then(|p|p.vehicle)else{return(Observed::default(),None)};
    let Some(truck)=world.resource::<Fleet>().all.get(&id)else{return(Observed::default(),None)};
    if truck.kind!=VehicleKind::Unimog{return(Observed::default(),None)}
    let active=truck.working;
    let subject=truck.pos;
    let transfer=world.resource::<MachineSupply>().transferred.get(&id).copied().unwrap_or(0.);
    let gas:Vec<_>=world.resource::<GasFlow>().0.iter().map(|b|b.0).collect();
    let n_buildings=world.resource::<Buildings>().all.len();
    let n_vehicles=world.resource::<Fleet>().all.len();
    let n_robots=world.resource::<Robots>().all.len();
    let n_helpers=world.resource::<Helpers>().assigned.len();
    let mut slots=world.query::<(&ModelSlot,Option<&ModelReady>)>();
    let (n_slots,n_ready,n_pipes)=slots.iter(world).fold((0usize,0usize,0usize),|(n,a,p),(s,r)|
        (n+1,a+usize::from(r.is_some()),p+usize::from(r.is_some()&&s.key=="rohr_segment")));
    let mut vq=world.query_filtered::<&VehicleModel,With<ModelReady>>();
    let n_vready=vq.iter(world).count();
    let mut rq=world.query_filtered::<&RobotModelId,With<ModelReady>>();
    let n_rready=rq.iter(world).count();
    let ready=n_buildings>=7&&n_vehicles>=2&&n_robots>=2&&n_pipes>0&&n_vready>=2&&n_rready>=2
        &&n_ready>=n_slots.saturating_sub(1);
    let settled=settled(r,ready&&ground_ready(world,subject),t,frame);
    let age=t-r.began;
    let mut mark=None;
    if wear_gpu::opted_in() {
        // Same fixture, seeded world and fixed simulation step. Ready only at the
        // fixed frame after ALL imported models, real transfer and helper assignment.
        if frame>=195 {queue(world,ActionKind::Drive(DriveIntent{work:true,..default()}));}
        if settled&&transfer>0.&&!gas.is_empty()&&n_helpers>=1&&!r.perf_ready{
            let seed=world.resource::<RoundInfo>().seed;
            let mut signature=14695981039346656037u64;
            for (id,b) in world.resource::<Buildings>().all.iter(){
                for x in [id.0 as u64,b.pos.x.to_bits(),b.pos.y.to_bits(),b.pos.z.to_bits()]{
                    signature=(signature^x).wrapping_mul(1099511628211);
                }
            }
            info!("E154_PERF_READY {{\"building_count\":{n_buildings},\"vehicle_count\":{n_vehicles},\"robot_count\":{n_robots},\"ready_model_count\":{n_ready},\"camera\":\"network\",\"layout_hash\":\"{seed}-{signature:016x}\",\"sim_step_s\":0.0166666667}}");
            world.resource_mut::<WearPerfReady>().0=true;
            r.perf_ready=true;
        }
        r.done=world.resource::<WearPerfReady>().1>=210;
    }else{
        match r.stage{
            0 if settled&&transfer==0.&&gas.is_empty()=>{
                mark=Some("dry");set_stage(r,1,t);
            }
            1 if age>=0.8=>set_stage(r,2,t),
            2 if age>=2.0&&transfer>0.&&!gas.is_empty()=>{
                mark=Some("flow");set_stage(r,3,t);
            }
            3 if age>=1.0=>set_stage(r,4,t),
            4 if transfer==0.&&gas.is_empty()&&!active=>{
                mark=Some("flow_end");set_stage(r,5,t);
            }
            5 if age>=5.0&&transfer==0.&&gas.is_empty()=>{
                mark=Some("dry_again");set_stage(r,6,t);
            }
            6 if age>=0.65=>r.done=true,
            _=>{}
        }
        if frame>=195{queue(world,ActionKind::Drive(DriveIntent{work:r.stage==2||r.stage==3,..default()}));}
    }
    (Observed{key:"gas-network".into(),owner:format!("truck-{}",id.0),active,ready,
        gas_flow:gas,transfer,pipes:true,..default()},mark)
}

#[derive(Default)]
struct Audit {
    heat:u8,frost:u8,wet:u8,soot:u8,
    hot_excluded:u8,frost_excluded:u8,wet_excluded:u8,
    eligible:usize,excluded:usize,stale:usize,unbound_materials:usize,
    snow_in_cabin:bool,extended:usize,sources:usize,classes:usize,atlases:usize,cache:usize,
}

fn audit(world:&mut World,obs:&Observed)->Audit{
    let mut a=Audit::default();
    let mut q=world.query::<(&MeshMaterial3d<WearMaterial>,Option<&WearBinding>,Option<&MeshTag>,Option<&GltfMaterialName>)>();
    let all:Vec<_>=q.iter(world).map(|(h,b,t,n)|(h.0.id(),b.cloned(),t.map(|t|t.value).unwrap_or_default(),n.map(|n|n.0.clone()))).collect();
    let materials=world.resource::<Assets<WearMaterial>>();
    let mut ext=HashSet::new();
    let mut sources=HashSet::new();
    let mut classes=HashSet::new();
    let mut atlas=HashSet::new();
    for (handle,b,tag,name) in all{
        ext.insert(handle);
        let Some(b)=b else {a.unbound_materials+=1;continue};
        sources.insert(b.source.id());
        if let Some(mat)=materials.get(handle){
            atlas.insert(mat.extension.masks.id());
            classes.insert((b.source.id(),mat.extension.parameters.to_array().map(f32::to_bits)));
        }
        let [frost,heat,soot,wet]=tag.to_le_bytes();
        if b.flags&HOT==0{a.hot_excluded=a.hot_excluded.max(heat);}
        if b.flags&FROST==0{a.frost_excluded=a.frost_excluded.max(frost);}
        if b.flags&WET==0{a.wet_excluded=a.wet_excluded.max(wet);}
        if b.flags&(HOT|FROST|WET)==0 {a.excluded+=1;}
        if matches!(b.owner,WearOwner::Vehicle(_))&&frost>0&&
            !name.as_deref().is_some_and(|n|n.ends_with(" / FrostTop")){
            a.snow_in_cabin=true;
        }
        let selected=obs.selected==Some(b.owner)||(obs.pipes&&matches!(b.owner,WearOwner::Pipe(_)));
        if selected {
            a.eligible+=1;
            a.heat=a.heat.max(heat);a.frost=a.frost.max(frost);a.wet=a.wet.max(wet);a.soot=a.soot.max(soot);
        }
        if obs.key=="atem" && matches!(b.owner,WearOwner::Tool(_,actor) if obs.owner==format!("player-{}",actor.0))&&heat>0{
            a.stale+=1;
        }
    }
    // The loaded material registry includes cached variants not currently visible.
    // Test all of them for a single shared atlas as well.
    for (_,m) in materials.iter(){atlas.insert(m.extension.masks.id());}
    a.extended=ext.len();a.sources=sources.len();a.classes=classes.len();a.atlases=atlas.len();
    a.cache=world.resource::<WearCache>().count();
    a
}

fn station(world:&mut World,r:&mut ReviewState,case:&str,frame:u32,t:f64)->(Observed,Option<&'static str>){
    use crate::{game::home_base::HomeBase,input::CameraMode,
        world_origin::{MainCamera,WorldOrigin,render_translation}};
    use bevy::math::DVec3;
    let base=world.resource::<HomeBase>();
    let c=base.workbench_center();
    let h=base.spec.deck_height_m;
    let (eye,target)=if case=="station:wear-roof"{
        (base.point(DVec3::new(0.,base.roof_top_y()+9.,-base.deck_half_length()-8.)),
         base.point(DVec3::new(0.,base.roof_top_y(),0.)))
    }else{
        (base.point(DVec3::new(c.x+1.,h+1.35,c.y-2.25)),
         base.point(DVec3::new(c.x+0.65,h+0.55,c.y-0.18)))
    };
    let up=base.anchor;
    let origin=world.resource::<WorldOrigin>().0;
    world.resource_mut::<CameraMode>().set_if_neq(CameraMode::Fly);
    let mut q=world.query_filtered::<&mut Transform,With<MainCamera>>();
    if let Ok(mut camera)=q.single_mut(world){
        *camera=Transform::from_translation(render_translation(eye,origin))
            .looking_to((target-eye).as_vec3(),up.as_vec3());
    }
    let ready=ground_ready(world,target);
    let mut mark=None;
    if r.stage==0&&settled(r,ready,t,frame){
        mark=Some("station_cold");set_stage(r,1,t);
    }else if r.stage==1&&t-r.began>=0.95{r.done=true;}
    (Observed{key:"station-roof".into(),owner:"station".into(),ready,
        selected:Some(WearOwner::Station),..default()},mark)
}

fn step(world:&mut World){
    if *world.resource::<State<GameState>>().get()!=GameState::Playing||*world.resource::<Role>()!=Role::Solo{return}
    let (frame,case,sequence,requested)={let c=world.resource::<Capture>();(c.frames,c.case.clone(),c.sequence.clone(),c.requested)};
    if requested{return;}
    let t=world.resource::<Time>().elapsed_secs_f64();
    let real=world.resource::<Time<Real>>().elapsed_secs_f64();
    let mut r=world.remove_resource::<ReviewState>().unwrap_or_default();
    let (obs,mark)=if case.starts_with("tool") {tool(world,&mut r,&case,frame,t)}
        else if case.starts_with("vehicle:"){vehicle(world,&mut r,frame,t)}
        else if case=="machines:network"{network(world,&mut r,frame,t)}
        else if case.starts_with("station:wear-"){station(world,&mut r,&case,frame,t)}
        else {(Observed::default(),None)};
    if let Some(phase)=mark{
        r.phase=phase;
        info!("E154_PHASE {{\"case\":\"{case}\",\"phase\":\"{phase}\",\"ready\":{},\"frame\":{frame},\"t_s\":{real:.6}}}",obs.ready);
    }
    if !wear_gpu::opted_in()&&!r.phase.is_empty(){
        let stride=std::env::var("EISPLANET_REVIEW_WEAR_STRIDE").ok().and_then(|s|s.parse::<u32>().ok()).unwrap_or(3).clamp(1,30);
        if mark.is_some()||frame%stride==0{
            let a=audit(world,&obs);
            let phase=r.phase;
            info!(concat!("E154_OBSERVE {{\"case\":\"{}\",\"phase\":\"{}\",\"frame\":{},\"t_s\":{:.6},",
                "\"owner\":\"{}\",\"key\":\"{}\",\"ready\":{},\"active\":{},\"confirmed_use\":{},",
                "\"heat_max\":{},\"heat_excluded_max\":{},\"frost_max\":{},\"frost_excluded_max\":{},",
                "\"wet_max\":{},\"wet_excluded_max\":{},\"soot_max\":{},\"eligible_meshes\":{},\"excluded_meshes\":{},",
                "\"extended_handles\":{},\"source_handles\":{},\"wear_sheet_handles\":{},\"material_mask_classes\":{},",
                "\"cache_count\":{},\"particle_material_copies\":{},\"gas_flow\":{:?},\"transfer_amount\":{:.9},",
                "\"snow_in_cabin\":{},\"cockpit\":{},\"stale_hot_mounts\":{}}}"),
                case,phase,frame,real,obs.owner,obs.key,obs.ready,obs.active,obs.confirmed,
                a.heat,a.hot_excluded,a.frost,a.frost_excluded,a.wet,a.wet_excluded,a.soot,a.eligible,a.excluded,
                a.extended,a.sources,a.atlases,a.classes,a.cache,a.unbound_materials,obs.gas_flow,obs.transfer,
                a.snow_in_cabin,obs.cockpit,a.stale);
            if let Some(dir)=sequence{
                let path=dir.join(format!("frame-{frame:05}.png"));
                if !path.exists(){
                    world.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
                    info!("E154_CAPTURE {{\"frame\":{frame},\"t_s\":{real:.6}}}");
                }
            }
        }
    }
    world.insert_resource(r);
}
