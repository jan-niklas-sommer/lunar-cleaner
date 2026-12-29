//! E255 native integration of the existing E178 footprint/tread painter.
//! One bounded optical mesh, actual confirmed local movement and exact
//! published snow receiving triangles; no new game state or simulation.
use super::*;
use super::ground_contacts::{self,GroundContactFrame,GroundRead,Key,Mode,NativeGroundContacts,Sample,SnowPatch,SurfaceToken};
use bevy::{asset::AssetEventSystems,camera::{primitives::MeshAabb,visibility::{RenderLayers,VisibilitySystems}},
    ecs::system::SystemState,light::{NotShadowCaster,NotShadowReceiver},transform::TransformSystems};
use std::collections::{BTreeMap,BTreeSet};

#[path="../../src/studio/tracks/mod.rs"]
mod e178;
use e178::{Contact,MarkStyle,TrackPool};

const CAPACITY:usize=80;
const MAX_TOKENS:usize=64;
const LOCAL_RANGE_M:f64=32.;
const MAX_STAMPS_PER_FRAME:usize=2;
const TREAD_SPACING_M:f64=0.265;
const BOOT_SPACING_M:f64=0.68;

#[derive(Clone,Copy)]
struct WalkMotion {key:Key,source:u64,confirmed_frame:u64,now:f64,frame:LocalFrame,
    foot:transport::BodyPose,distance:f64}
#[derive(Clone,Copy)]
struct Seen {body:DVec3,frame:u64,carry:f64,snow:bool}
#[derive(Component)]
struct TrackDraw;
struct Draw {entity:Entity,mesh:Handle<Mesh>,material:Handle<StandardMaterial>,revision:u64}
#[derive(Resource)]
struct NativeTracks{
    key:Option<Key>,anchor:Option<DVec3>,pruned_at:Option<DVec3>,
    pool:TrackPool,draw:Option<Draw>,tokens:BTreeMap<u64,SurfaceToken>,next_token:u64,
    scene_version:Option<(u64,u64,u64)>,mode:Option<Mode>,last_walk:Option<Seen>,
    motion:Option<WalkMotion>,next_left:bool,wheels:[Option<Seen>;4],round_robin:usize,
}
impl Default for NativeTracks{
    fn default()->Self{
        Self{key:None,anchor:None,pruned_at:None,pool:TrackPool::new(CAPACITY).expect("fixed E178 track pool"),
            draw:None,tokens:BTreeMap::new(),next_token:0,scene_version:None,mode:None,last_walk:None,
            motion:None,next_left:true,wheels:[None;4],round_robin:0}
    }
}
pub(super) fn install(app:&mut App){
    if !app.world().contains_resource::<native_book::NativeBookController>(){return;}
    app.init_resource::<NativeTracks>().init_resource::<GroundContactFrame>()
        .add_systems(PostUpdate,submit.in_set(NativeGroundContacts)
            .after(native_object_scene).after(native_book::NativeBookVisibilityReady)
            .after(TransformSystems::Propagate).after(VisibilitySystems::VisibilityPropagate)
            .before(living_tick).before(VisibilitySystems::CheckVisibility).before(AssetEventSystems));
}
fn owned(world:&World,draw:&Draw)->bool{
    world.get::<TrackDraw>(draw.entity).is_some()&&world.get::<ChildOf>(draw.entity).is_none()
        &&world.get::<Mesh3d>(draw.entity).is_some_and(|m|m.0.id()==draw.mesh.id())
        &&world.get::<MeshMaterial3d<StandardMaterial>>(draw.entity).is_some_and(|m|m.0.id()==draw.material.id())
}
fn release_draw(world:&mut World,draw:Draw){
    if !owned(world,&draw){return;}
    let _=world.despawn(draw.entity);
    if let Some(mut assets)=world.get_resource_mut::<Assets<Mesh>>(){let _=assets.remove(draw.mesh.id());}
    if let Some(mut assets)=world.get_resource_mut::<Assets<StandardMaterial>>(){let _=assets.remove(draw.material.id());}
}
fn reset(world:&mut World,state:&mut NativeTracks,key:Option<Key>){
    if let Some(draw)=state.draw.take(){release_draw(world,draw);}
    *state=NativeTracks{key,..default()};
}
pub(super) fn clear(world:&mut World){
    if let Some(mut contact)=world.get_resource_mut::<GroundContactFrame>(){contact.0=None;}
    if world.contains_resource::<NativeTracks>(){
        world.resource_scope(|world,mut state:Mut<NativeTracks>|reset(world,&mut state,None));
    }
}
/// Call from the existing accepted postdispatch record_tool hook, never from
/// input keys or local render-camera displacement. Vehicle contact has its own
/// actual same-owner wheel pose below; never treat the parked foot as moving.
pub(super) fn record(world:&mut World,play:&NativeSessionPlay,tick:&ControlsTick,input:ControlFrame,
    frame:LocalFrame,ready:bool){
    if !world.contains_resource::<NativeTracks>(){return;}
    let data=(||->Option<WalkMotion>{
        let key=ground_contacts::key(world,play)?;
        let foot=tick.hud.confirmed_local_pose?;
        let movement=tick.session.movement;
        let distance=tick.session.grounded_distance_m;
        if !ready||input.simulation_paused||!input.local.controls_enabled||input.local.shop_open
            ||!foot.grounded||native_swim::occupied_hands(world,&foot)||tick.session.authority_fault.is_some()
            ||tick.movement_warning.is_some()||tick.movement_backpressure
            ||movement.jumped||movement.landed||movement.entered_water||movement.blocked
            ||!movement.simulated_dt_s.is_finite()||movement.simulated_dt_s<=0.
            ||!distance.is_finite()||distance<0.||distance>movement.simulated_dt_s*20.+0.10
        {return None;}
        let now=world.get_resource::<Time>()?.elapsed_secs_f64();
        Some(WalkMotion{key,source:play.bridge.source_sequence()?,confirmed_frame:play.bridge.confirmed_world_time()?.confirmed_frame,
            now,frame,foot,distance})
    })();
    world.resource_mut::<NativeTracks>().motion=data;
}
fn token_id(tokens:&mut BTreeMap<u64,SurfaceToken>,next:&mut u64,token:SurfaceToken)->Option<u64>{
    if let Some((&id,_))=tokens.iter().find(|(_,value)|**value==token){return Some(id);}
    if tokens.len()>=MAX_TOKENS{return None;}
    *next=next.checked_add(1)?;
    tokens.insert(*next,token);Some(*next)
}
fn prune_tokens(state:&mut NativeTracks){
    let mut used=BTreeSet::new();
    state.pool.retain(|c|{used.insert(c.surface);true});
    state.tokens.retain(|id,_|used.contains(id));
}
fn prune_invalid(world:&World,state:&mut NativeTracks,read:&GroundRead,anchor:DVec3){
    let Some(stream)=world.get_resource::<GlobalStreamRender>()else{return;};
    let versions=(read.source,stream.stats().total_activated,stream.stats().total_released_meshes);
    let far=state.pruned_at.is_none_or(|p|p.distance_squared(read.observer)>4.*4.);
    if state.scene_version!=Some(versions)||far {
        state.pruned_at=Some(read.observer);state.scene_version=Some(versions);
        // Only a bounded set of referenced real row identities is examined,
        // never the entire Frost grid or all resident mesh geometry.
        let invalid=state.tokens.iter().filter(|(_,token)|!ground_contacts::still_current(world,**token))
            .map(|(&id,_)|id).collect::<BTreeSet<_>>();
        let frost=world.get_resource::<NativeSessionPlay>().and_then(|play|play.bridge.surface());
        state.pool.retain(|c|{
            let p=anchor+c.position.as_dvec3();
            !invalid.contains(&c.surface)&&p.distance_squared(read.observer)<=LOCAL_RANGE_M*LOCAL_RANGE_M
                &&frost.is_some_and(|f|global_living_nature::track_has_snow(f,p))
        });
        prune_tokens(state);
    }
}
fn stamp(world:&World,state:&mut NativeTracks,anchor:DVec3,point:DVec3,heading:DVec3,style:MarkStyle)->bool{
    let Some(patch)=SnowPatch::build(world,point)else{return false;};
    let (Some((body,normal,token)),Some(heading))=(patch.project(world,point),heading.try_normalize())else{return false;};
    let Some(id)=token_id(&mut state.tokens,&mut state.next_token,token)else{return false;};
    let center=Contact{position:(body-anchor).as_vec3(),normal:normal.as_vec3(),surface:id};
    let tokens=&mut state.tokens;let next=&mut state.next_token;
    let mut project=|p:Vec3,_:Vec3|->Option<Contact>{
        let (body,normal,token)=patch.project(world,anchor+p.as_dvec3())?;
        let surface=token_id(tokens,next,token)?;
        Some(Contact{position:(body-anchor).as_vec3(),normal:normal.as_vec3(),surface})
    };
    let accepted=state.pool.stamp(center,heading.as_vec3(),style,&mut project);
    // Ordinarily only a few nearby chunk tokens exist. Compact at a bounded
    // high water mark rather than traversing all historic stamp probes on
    // every accepted/failed new mark.
    if state.tokens.len()>=MAX_TOKENS/2{prune_tokens(state);}
    accepted
}
fn walk_stamp(world:&World,state:&mut NativeTracks,read:&GroundRead,anchor:DVec3)->bool{
    let Some(motion)=state.motion.take()else{state.last_walk=None;return false;};
    let Some(foot)=read.foot else{state.last_walk=None;return false;};
    let Some(contact)=read.contacts.first().copied()else{state.last_walk=None;return false;};
    if motion.key!=read.key||motion.source>read.source||motion.frame!=read.frame
        ||motion.confirmed_frame!=read.confirmed_frame||motion.now.to_bits()!=read.now.to_bits()
        ||motion.foot!=foot {state.last_walk=None;return false;}
    let current=Seen{body:contact.body,frame:read.confirmed_frame,carry:0.,snow:contact.snow};
    let previous=state.last_walk.replace(current);
    let Some(old)=previous else{return false;};
    if read.confirmed_frame<=old.frame||old.frame.checked_add(1)!=Some(read.confirmed_frame){return false;}
    let chord=old.body.distance(contact.body);
    // The existing owner accepted this ground-to-ground movement. A local
    // visual cadence cannot add movement, bridge an air/teleport interval or
    // manufacture additional ground contacts merely from a timer.
    if !chord.is_finite()||chord>motion.distance*1.25+0.07||chord>0.85||!contact.snow||!old.snow{return false;}
    let total=old.carry+motion.distance;
    if let Some(last)=state.last_walk.as_mut(){last.carry=total.rem_euclid(BOOT_SPACING_M);}
    if motion.distance<=1e-6||chord<=1e-6||total<BOOT_SPACING_M{return false;}
    let Some(up)=contact.body.try_normalize()else{return false;};
    let travel=contact.body-old.body;
    let Some(heading)=(travel-up*travel.dot(up)).try_normalize()else{return false;};
    // First-person body has no separate measured boot mesh. Alternating
    // cosmetic side offset, grounded only on actual supported body path.
    let left=state.next_left;state.next_left=!left;
    let side=heading.cross(up);
    let point=contact.body+side*if left{-0.085}else{0.085};
    stamp(world,state,anchor,point,heading,MarkStyle::boot(left))
}
fn tread_stamps(world:&World,state:&mut NativeTracks,read:&GroundRead,anchor:DVec3){
    state.motion=None;state.last_walk=None;
    let old=state.wheels;state.wheels=[None;4];
    let mut emitted=0;
    for offset in 0..4{
        let lane=(state.round_robin+offset)%4;
        let Some(Sample{body,heading,width,snow,..})=read.contacts.iter().copied().find(|c|usize::from(c.lane)==lane)else{continue;};
        let current=Seen{body,frame:read.confirmed_frame,carry:0.,snow};
        state.wheels[lane]=Some(current);
        let Some(old)=old[lane]else{continue;};
        if read.confirmed_frame==old.frame {
            // Multiple renders of one actual frame cannot advance a track.
            if body.distance_squared(old.body)<=1e-6{state.wheels[lane]=Some(old);}
            continue;
        }
        let distance=old.body.distance(body);
        if old.frame.checked_add(1)!=Some(read.confirmed_frame)||!old.snow||!snow||!distance.is_finite()
            ||distance>1.0{continue;}
        let total=old.carry+distance;
        state.wheels[lane]=Some(Seen{carry:total.rem_euclid(TREAD_SPACING_M),..current});
        if distance<=1e-6||total<TREAD_SPACING_M||emitted>=MAX_STAMPS_PER_FRAME{continue;}
        // No guessed continuous tyre path: use only the current measured
        // actual wheel contact. Skip intermediate imprints at high speed,
        // never interpolate through a lift, gap or missing support.
        emitted+=1;
        let _=stamp(world,state,anchor,body,heading,MarkStyle::tire(width));
    }
    state.round_robin=(state.round_robin+1)%4;
}
fn publish(world:&mut World,state:&mut NativeTracks,read:&GroundRead,anchor:DVec3)->Option<()>{
    if state.pool.stats().active==0{
        if let Some(draw)=state.draw.take(){release_draw(world,draw);}
        return Some(());
    }
    let transform=ground_contacts::body_transform(read.frame,anchor)?;
    if let Some(draw)=state.draw.as_ref(){
        if !owned(world,draw){state.draw=None;return None;}
    }
    if state.draw.as_ref().is_none_or(|d|d.revision!=state.pool.revision()){
        let mesh=state.pool.mesh();
        let aabb=mesh.get_aabb()?;
        if let Some(draw)=state.draw.as_mut(){
            {
                let mut assets=world.get_resource_mut::<Assets<Mesh>>()?;
                let mut current=assets.get_mut(&draw.mesh)?;
                *current=mesh;
            }
            draw.revision=state.pool.revision();
            world.entity_mut(draw.entity).insert(aabb);
        }else{
            let mesh=world.resource_mut::<Assets<Mesh>>().add(mesh);
            let material=world.resource_mut::<Assets<StandardMaterial>>().add(e178::material());
            let entity=world.spawn((TrackDraw,Name::new("E178 local confirmed snow impressions"),Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),transform,GlobalTransform::from(transform),aabb,Visibility::Visible,
                InheritedVisibility::VISIBLE,RenderLayers::layer(0),NotShadowCaster,NotShadowReceiver,SceneContactTag::Ignore)).id();
            state.draw=Some(Draw{entity,mesh,material,revision:state.pool.revision()});
        }
    }
    if let Some(draw)=state.draw.as_ref(){
        let global=GlobalTransform::from(transform);
        if world.get::<Transform>(draw.entity)!=Some(&transform)||world.get::<GlobalTransform>(draw.entity)!=Some(&global){
            world.entity_mut(draw.entity).insert((transform,global));
        }
    }
    Some(())
}
fn submit(world:&mut World,cameras:&mut SystemState<Query<(&GlobalTransform,&Camera),With<GlobalCamera>>>){
    let camera=cameras.get(world).ok().and_then(|q|q.single().ok().filter(|(_,c)|c.is_active)
        .map(|(global,_)|global.translation()));
    let read=camera.and_then(|camera|ground_contacts::read(world,camera));
    // Ground-contact read has no track ownership and is used by the one
    // existing grass/wind consumer; no second plant presentation.
    world.resource_mut::<GroundContactFrame>().0=read.clone();
    world.resource_scope(|world,mut state:Mut<NativeTracks>|{
        let Some(read)=read else{reset(world,&mut state,None);return;};
        if state.key!=Some(read.key) {reset(world,&mut state,Some(read.key));}
        let reduced=world.get_resource::<cozy_menu::FieldState>().is_none_or(|b|b.quiet);
        if reduced {reset(world,&mut state,Some(read.key));return;}
        if state.anchor.is_some_and(|p|p.distance_squared(read.observer)>64.*64.){
            reset(world,&mut state,Some(read.key));
        }
        let anchor=*state.anchor.get_or_insert(read.observer);
        prune_invalid(world,&mut state,&read,anchor);
        if state.mode!=Some(read.mode){
            state.mode=Some(read.mode);state.last_walk=None;state.wheels=[None;4];
        }
        match read.mode{
            Mode::Foot=>{state.wheels=[None;4];let _=walk_stamp(world,&mut state,&read,anchor);},
            Mode::Vehicle{..}=>tread_stamps(world,&mut state,&read,anchor),
            Mode::Other=>{state.motion=None;state.last_walk=None;state.wheels=[None;4];},
        }
        if publish(world,&mut state,&read,anchor).is_none(){reset(world,&mut state,Some(read.key));}
    });
}

/// Called by the existing living_tick after this system. It may keep its own
/// foot fallback only for legacy callers without this native owner. Current
/// unknown contact is explicitly empty, not a parked foot or camera point.
pub(super) fn current_living(world:&World)->Option<(Mode,DVec3,Vec<DVec3>)>{
    let actual=world.get_resource::<GroundContactFrame>()?.0.as_ref()?;
    let play=world.get_resource::<NativeSessionPlay>()?;
    let pilot=world.get_resource::<Pilot>()?;
    if ground_contacts::key(world,play)!=Some(actual.key)||play.bridge.source_sequence()!=Some(actual.source)
        ||play.bridge.confirmed_world_time()?.confirmed_frame!=actual.confirmed_frame||pilot.frame!=actual.frame
        ||world.get_resource::<Time>()?.elapsed_secs_f64().to_bits()!=actual.now.to_bits(){return None;}
    Some((actual.mode,actual.observer,actual.contacts.iter().filter(|c|!c.snow).map(|c|c.body).collect()))
}
