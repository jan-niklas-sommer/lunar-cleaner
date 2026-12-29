//! E254 direct local positive heat receipt -> shallow rendered water ring.
//! The sole existing gameplay owner has already accepted the thaw. This
//! adapter never queries aim, starts a tool, modifies water, or pays anything.
use super::*;
use global_streaming_render::{WaterRingEvents,WaterRingUpload};
use bevy::transform::TransformSystems;
use transport::{ActionContact,ActionOutcome,EquipmentActionOutcome,SessionBinding};

const MAX_PENDING:usize=8;
// 8 confirmed 30 Hz world ticks = 0.267 s, no wall-clock rain simulation or
// catch-up burst from missing, hidden or unconfirmed weather frames.
const RAIN_BUCKET_TICKS:u64=8;
const RAIN_RADIUS_M:f64=8.;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct Key{
    generation:u64,world:replica::WorldIdentity,role:SessionRole,guest:Option<u64>,
}
#[derive(Clone,Copy)]
struct Receipt {source:u64,point:DVec3}
struct Batch {seen_at:f64,frontier:u64,frame:LocalFrame,receipts:Vec<Receipt>}
#[derive(Resource,Default)]
struct Ingress{key:Option<Key>,last_seen:Option<u64>,last_rain_bucket:Option<u64>,batch:Option<Batch>}
pub(super) fn install(app:&mut App){
    // No water plugin in the historical/nonvisual route: no added owner.
    if !app.world().contains_resource::<WaterRingEvents>()
        ||!app.world().contains_resource::<native_book::NativeBookController>(){return;}
    app.init_resource::<Ingress>()
        .add_systems(PostUpdate,submit.after(native_object_scene)
            // This system already makes the current HD stationary footprint
            // and camera hide decision. Reuse its exact stamp, never perform
            // a second collision sweep or consume a previous-frame permit.
            .after(native_book::NativeBookVisibilityReady)
            .after(TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(WaterRingUpload));
}
pub(super) fn clear(world:&mut World){
    if let Some(mut pending)=world.get_resource_mut::<Ingress>(){*pending=Ingress::default();}
    if let Some(mut rings)=world.get_resource_mut::<WaterRingEvents>(){rings.clear();}
}
fn key(world:&World,play:&NativeSessionPlay)->Option<Key>{
    let state=world.get_resource::<NativeVisualSession>()?;
    let role=play.bridge.role();
    let guest=play.bridge.guest_session();
    if !state.active||play.fatal_visual||play.bridge.fault().is_some()
        ||(role==SessionRole::Guest&&guest.is_none()){return None;}
    Some(Key{generation:state.generation,world:play.bridge.extended_world_identity()?,role,guest})
}
fn valid_guest(play:&NativeSessionPlay,binding:SessionBinding,source:u64)->bool{
    play.bridge.role()==SessionRole::Guest&&binding.peer==preview_coop::GUEST_PEER
        &&play.bridge.network_world()==Some(binding.world)
        &&play.bridge.guest_session()==Some(binding.session)
        &&play.bridge.source_sequence()==Some(source)
}
fn take_local_receipts(play:&NativeSessionPlay,tick:&ControlsTick)->Vec<Receipt>{
    let mut result=Vec::new();
    if tick.session.authority_fault.is_some(){return result;}
    match &tick.session.authority {
        SessionFrameAuthority::Solo(runtime)=>{
            let Some(economy)=play.bridge.economy()else{return result;};
            let Ok(rows)=tick.session.confirmed_direct_receipts()else{return result;};
            if rows.len()!=runtime.heat.receipts.len(){return result;}
            for (r,row) in runtime.heat.receipts.iter().zip(rows).rev().take(MAX_PENDING){
                if row.player==0&&row.tool_index==Some(r.tool_index)&&std::ptr::eq(row.delta,&r.delta)
                    &&r.delta.newly_thawed_m2.is_finite()&&r.delta.newly_thawed_m2>0.
                    &&economy.tools().get(r.tool_index).is_some_and(|t|
                        matches!(&t.effect,preview_economy::ForestHeatEffect::Direct)){
                    result.push(Receipt{source:row.sequence,point:r.contact.point});
                }
            }
        }
        SessionFrameAuthority::Host{network,..}=>{
            // The one locally accepted direct action and current actual Host
            // contact. Never attribute a guest/robot/configured due receipt
            // to this local contact, or borrow the prior frame's aim.
            if let Some(e)=play.bridge.economy()
                &&network.configured_due_actions.is_empty()
                &&let Some(g)=network.host_contact
                &&let Some(a)=network.local_action.as_ref().and_then(|r|r.as_ref().ok())
                &&a.initiating_peer==preview_coop::HOST_PEER&&!a.accepted_object&&!a.accepted_configured&&a.denial.is_none()
                &&a.tool_index.is_some_and(|i|e.tools().get(i).is_some_and(|t|
                    matches!(&t.effect,preview_economy::ForestHeatEffect::Direct)))
                &&let Some(d)=a.delta.as_deref()
                &&d.accepted.peer==preview_coop::HOST_PEER&&play.bridge.source_sequence()==Some(d.sequence)
                &&a.credited_m2.is_finite()&&a.credited_m2>0.&&d.frost.newly_thawed_m2.is_finite()&&d.frost.newly_thawed_m2>0.
            {result.push(Receipt{source:d.sequence,point:g.point});}
        }
        SessionFrameAuthority::Guest{..}=>{
            // Existing ControlsTick action events are authenticated, matched
            // against the local actor's actual applied ground delta. No
            // cumulative ACK, stale selection or other player's paid action.
            if play.bridge.guest_equipment_v9_status().1 {
                if let Some((equipped,..))=play.controls.guest_equipped_tool(&play.bridge){
                    for (binding,d) in tick.received_guest_equipment_actions().take(MAX_PENDING){
                        if d.equipped==equipped&&valid_guest(play,binding,d.source_sequence)
                            &&let EquipmentActionOutcome::Accepted{contact:ActionContact::Ground{point_body,changed:true,..},..}=d.outcome
                        {result.push(Receipt{source:d.source_sequence,point:DVec3::from_array(point_body)});}
                    }
                }
            }else if play.bridge.guest_action_v8_status().1 {
                for (binding,d) in tick.received_guest_action_decisions().take(MAX_PENDING){
                    if valid_guest(play,binding,d.source_sequence)
                        &&let ActionOutcome::Accepted{contact:ActionContact::Ground{point_body,changed:true,..},..}=d.outcome
                    {result.push(Receipt{source:d.source_sequence,point:DVec3::from_array(point_body)});}
                }
            }
        }
    }
    result.sort_by_key(|r|r.source);
    result.dedup_by_key(|r|r.source);
    result
}
/// Called within the real native post-dispatch tool callback (the stream and
/// play resources are scoped out there). Copy only tiny already accepted body
/// receipt points. The existing actual PostUpdate scene independently proves
/// the visible water geometry after those resources have been returned.
pub(super) fn record(world:&mut World,play:&NativeSessionPlay,tick:&ControlsTick,
    input:ControlFrame,frame:LocalFrame,ready:bool){
    if !world.contains_resource::<Ingress>(){return;}
    let current=key(world,play);
    let valid=current.is_some()&&ready&&!input.simulation_paused&&input.local.controls_enabled&&!input.local.shop_open
        &&play.history_ready&&play.snow_ready&&tick.session.authority_fault.is_none()
        &&tick.hud.confirmed_local_pose.is_some();
    let time=world.get_resource::<Time>().map(Time::elapsed_secs_f64);
    let frontier=play.bridge.source_sequence();
    let receipts=if valid{take_local_receipts(play,tick)}else{Vec::new()};
    world.resource_scope(|world,mut state:Mut<Ingress>|{
        if state.key!=current{
            *state=Ingress{key:current,..default()};
            if let Some(mut rings)=world.get_resource_mut::<WaterRingEvents>(){rings.clear();}
        }
        state.batch=None;
        let (Some(now),Some(end))=(time,frontier)else{return;};
        if !valid||!now.is_finite(){return;}
        let mut accepted=Vec::new();
        for r in receipts {
            if r.source==0||r.source>end||!r.point.is_finite()
                ||state.last_seen.is_some_and(|last|last>=r.source){continue;}
            // Consume even when the real optical receiving mesh is outside
            // the supported shallow region. Never replay a stale receipt.
            state.last_seen=Some(r.source);accepted.push(r);
        }
        if !accepted.is_empty(){state.batch=Some(Batch{seen_at:now,frontier:end,frame,receipts:accepted});}
    });
}
fn current_scene(world:&World)->Option<(Key,f64,LocalFrame,u64)>{
    let play=world.get_resource::<NativeSessionPlay>()?;
    let key=key(world,play)?;
    let pilot=world.get_resource::<Pilot>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let view=world.get_resource::<WorldView>()?;
    let decor=world.get_resource::<GlobalDecorBridge>()?;
    let read=decor.status().view?;
    let center=view.center?;
    let stamp=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    let now=world.get_resource::<Time>()?.elapsed_secs_f64();
    let frontier=play.bridge.source_sequence()?;
    if !now.is_finite()||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()
        ||world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())
        ||!play.history_ready||!play.snow_ready||play.object_scene_frame!=Some(pilot.frame)
        ||play.object_stamp!=Some(stamp)||play.object_guest_session!=key.guest
        ||(key.role==SessionRole::Guest&&play.guest_camera_frame!=Some(pilot.frame))
        ||!stream.observers_ready()||stream.frame()!=pilot.frame||stream.stats().last_error.is_some()
        ||(play.normal_tree_tag.is_some()&&!normal_foot_is_current(play,pilot,stream,Some(decor),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>()))
        ||decor.status().error.is_some()||read.frame!=pilot.frame||read.stream_tick!=stream.stats().ticks
        ||center.distance_squared(read.observer)>1e-20||decor.applied_presentation().is_none()
        ||decor.applied_presentation()!=decor.decor().presentation_key()
    {return None;}
    Some((key,now,pilot.frame,frontier))
}
// A deterministic cosmetic precipitation candidate, not an E176 particle
// hit or a gameplay event. Only the exact received current water triangle
// and authoritative clear snow/exterior read can turn it into a ring.
fn cosmetic_rain_direction(seed:u64,bucket:u64,observer:DVec3,radius:f64)->Option<DVec3>{
    fn hash(mut v:u64)->f64{
        v=v.wrapping_add(0x9e3779b97f4a7c15);
        v=(v^(v>>30)).wrapping_mul(0xbf58476d1ce4e5b9);
        v=(v^(v>>27)).wrapping_mul(0x94d049bb133111eb);
        ((v^(v>>31))>>11) as f64/((1u64<<53) as f64)
    }
    if !observer.is_finite()||!radius.is_finite()||radius<RAIN_RADIUS_M{return None;}
    let up=observer.try_normalize()?;
    let x=up.any_orthonormal_vector();
    let z=up.cross(x);
    let angle=std::f64::consts::TAU*hash(seed^bucket);
    let tangent_radius=(0.5+(RAIN_RADIUS_M-0.5)*hash(seed.rotate_left(19)^bucket).sqrt())/radius;
    (up+(x*angle.cos()+z*angle.sin())*tangent_radius).try_normalize()
}
fn rain_request(world:&World,frame:LocalFrame)->Option<(u64,DVec3)> {
    let play=world.get_resource::<NativeSessionPlay>()?;
    let visual=world.get_resource::<NativeVisualSession>()?;
    let time=play.bridge.confirmed_world_time()?;
    let weather=visual.current_weather(time.phase_tick)?;
    let actual=world.get_resource::<WeatherPresentation>()?;
    let projected=weather.decorative.as_ref()?;
    if !actual.enabled||!actual.precipitation||actual.reduced_motion||!actual.input.exterior
        ||!projected.enabled||!projected.precipitation||projected.reduced_motion||!projected.input.exterior
        ||weather.hud.confirmed_cover!=Some(0.)
        ||!weather.shared.ice_rain.is_finite()||weather.shared.ice_rain<=0.05
        ||!actual.input.ice_rain.is_finite()||actual.input.ice_rain<=0.05
        ||actual.input.visual_time_s.to_bits()!=weather.visual_time_s.to_bits()
        // Compare only the actual precipitation owner fields; independent
        // approved volume fog may adjust its own fog scalar later.
        ||actual.input.ice_rain.to_bits()!=projected.input.ice_rain.to_bits()
        ||actual.input.camera_world!=projected.input.camera_world
        ||actual.input.origin_world!=projected.input.origin_world
        ||world.get_resource::<cozy_menu::FieldState>()?.quiet
        ||world.get_resource::<GlobalWaterSettings>().is_none_or(|s|
            s.quality==GlobalWaterQuality::Low||s.reduced_motion)
    {return None;}
    let observer=DVec3::from_array(play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?.camera_origin);
    let rendered_eye=frame.local_to_body(actual.input.camera_world.as_dvec3());
    // The projected original weather and actual body camera must still be
    // this current rebased exterior observer, not a prior pose or garage.
    if !observer.is_finite()||!rendered_eye.is_finite()||observer.distance_squared(rendered_eye)>0.05*0.05
    {return None;}
    Some((time.phase_tick/RAIN_BUCKET_TICKS,observer))
}
fn submit(world:&mut World){
    world.resource_scope(|world,mut state:Mut<Ingress>|{
        let Some((key,now,frame,frontier))=current_scene(world)else{
            state.batch=None;
            state.last_rain_bucket=None;
            if let Some(mut rings)=world.get_resource_mut::<WaterRingEvents>(){rings.clear();}
            return;
        };
        if state.key!=Some(key){
            *state=Ingress{key:Some(key),..default()};
            if let Some(mut rings)=world.get_resource_mut::<WaterRingEvents>(){rings.clear();}
            return;
        }
        // Actual later local/fleet/automation receipts may advance the
        // monotone frontier in this same frame. They cannot change this
        // already accepted body-space optical event. Unknown/later frames
        // and restored/rejoined worlds must not replay it.
        let batch=state.batch.take().filter(|b|
            b.seen_at.to_bits()==now.to_bits()&&b.frame==frame&&b.frontier<=frontier);
        world.resource_scope(|world,mut rings:Mut<WaterRingEvents>|{
            let Some(stream)=world.get_resource::<GlobalStreamRender>()else{return;};
            // Direct positive receipts retain their original priority, old
            // attempt-rate frontier and maximum capacity, even during rain.
            if let Some(batch)=batch {
                for receipt in batch.receipts.into_iter().rev() {
                    if rings.note_shallow_melt(world,stream,receipt.point,now){break;}
                }
            }
            let Some((bucket,observer))=rain_request(world,frame)else{
                rings.clear_rain();
                state.last_rain_bucket=None;
                return;
            };
            // Never replay old or skipped buckets. First current state just
            // seeds the frontier; a failed geometric witness consumes it.
            // Expensive receiver checks/candidate construction only run on a
            // newly confirmed bucket, not every native render frame.
            let Some(prior)=state.last_rain_bucket else{state.last_rain_bucket=Some(bucket);return;};
            if bucket<prior{rings.clear_rain();return;}
            if bucket==prior{return;}
            state.last_rain_bucket=Some(bucket);
            let (Some(play),Some(view))=(world.get_resource::<NativeSessionPlay>(),world.get_resource::<WorldView>())else{return;};
            if !matches!(view.support.weather_support_site(observer),preview_world_support::WeatherSupportSite::Exterior){
                rings.clear_rain();return;
            }
            let Some(direction)=cosmetic_rain_direction(view.terrain.seed(),bucket,observer,view.terrain.radius_m())else{return;};
            let Some(frost)=play.bridge.surface()else{return;};
            rings.note_weather_drop(world,stream,direction,now,|centre|
                centre.distance_squared(observer)<=9.*9.
                &&centre.try_normalize().is_some_and(|d|frost.frost_at(d)==Some(0))
                &&matches!(view.support.weather_support_site(centre),preview_world_support::WeatherSupportSite::Exterior));
        });
    });
}
#[cfg(test)]
mod rain_direction_source_tests{
    use super::*;
    #[test]
    fn cosmetic_candidates_are_stable_bounded_and_do_not_need_a_wall_clock(){
        let observer=DVec3::Y*2001.8;
        let a=cosmetic_rain_direction(42,19,observer,2000.).unwrap();
        let b=cosmetic_rain_direction(42,19,observer,2000.).unwrap();
        assert_eq!(a,b);
        assert!(a.distance_squared(DVec3::Y)*2000.*2000.<=RAIN_RADIUS_M*RAIN_RADIUS_M);
        assert!(cosmetic_rain_direction(42,19,DVec3::ZERO,2000.).is_none());
    }
}
