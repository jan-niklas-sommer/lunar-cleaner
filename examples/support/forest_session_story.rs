//! E248 native read-only village awakening, bound to the actual Solo/Host
//! story owner or exact authenticated optional Guest StoryView and currently
//! published E244 roots. No new clock, progress region, save or payment.
use super::*;
use global_village_presentation::{GlobalVillagePresentation,VillagePresentationTick};
use progression::ProgressWorldId;
use std::time::{Duration,Instant};

const VISIT_INTEREST:Duration=Duration::from_secs(6);
// An observed current view earns one later same-visit renewal, not a
// permanent retry loop over an increasingly large host surface.
const VISIT_RENEW_COOLDOWN:Duration=Duration::from_secs(12);
#[derive(Resource,Default)]
struct NativeStorySession {
    active:bool, v7:bool,world:Option<ProgressWorldId>, last_sequence:Option<u64>,
    presenter:Option<GlobalVillagePresentation>,last_counts:Option<(usize,usize)>,last_error:Option<String>,
    guest_binding:Option<(replica::WorldIdentity,u64)>,visit:Option<layout::VillageId>,visit_until:Option<Instant>,
    visit_retry_after:Option<Instant>,visit_had_current:bool,
}
impl NativeStorySession {
    fn clear_view(&mut self,world:&mut World){
        if let Some(mut presenter)=self.presenter.take(){presenter.clear(world);}
        self.last_counts=None;
    }
    fn fresh(&mut self,world:&mut World,active:bool){self.clear_view(world);let v7=self.v7;*self=Self{active,v7,..default()};}
    fn clear_visit(&mut self){self.visit=None;self.visit_until=None;self.visit_retry_after=None;self.visit_had_current=false;}
    fn arm_visit_window(&mut self,now:Instant){
        self.visit_until=Some(now+VISIT_INTEREST);self.visit_retry_after=Some(now+VISIT_RENEW_COOLDOWN);
        self.visit_had_current=false;
    }
    /// Call only from an actual confirmed current near-village foot read. A
    /// successful view may later become stale within the SAME visit. Renew it
    /// once when the cooldown elapses, then require another real confirmed
    /// view before permitting another renewal of this visit.
    fn observe_visit(&mut self,visit:Option<layout::VillageId>,current:bool,now:Instant)->bool{
        if visit!=self.visit {
            self.clear_visit();self.visit=visit;
            if visit.is_some()&&!current{self.arm_visit_window(now);}
        }
        if visit.is_none(){return false;}
        if current {
            self.visit_until=None;self.visit_had_current=true;return false;
        }
        if self.visit_had_current&&self.visit_retry_after.is_none_or(|after|now>=after){self.arm_visit_window(now);}
        self.visit_until.is_some_and(|until|now<until)
    }
    fn error(&mut self,world:&mut World,message:String){
        self.clear_view(world);
        if self.last_error.as_ref()!=Some(&message){warn!("E248 native village presentation waiting: {message}");self.last_error=Some(message);}
    }
}
/// The old extended optional V7 still needs explicit BOTH-build opt-in.
/// Both explicitly selected Compact network owners use their actual
/// authenticated compact world/replica, not an old V7 story fallback. The
/// tool-only V12 and Compact Extended identities remain distinct.
fn compact_story_selected(play:&NativeSessionPlay)->bool{
    play.bridge.compact_network_selected()||play.bridge.compact_extended_network_selected()
}
pub(super) fn selected_story_world(play:&NativeSessionPlay)->Option<replica::WorldIdentity>{
    if compact_story_selected(play){play.bridge.network_world()}else{play.bridge.extended_world_identity()}
}
pub(super) fn optional_story_enabled(world:&World)->bool{
    world.get_resource::<NativeStorySession>().zip(world.get_resource::<NativeSessionPlay>())
        .is_some_and(|(s,p)|p.bridge.paged_ground_selected()||s.active&&(compact_story_selected(p)||s.v7&&p.bridge.extended_world_identity().is_some()))
}
/// Install once on the unified native session entry. After actual accepted
/// owner dispatch AND its frame close; no second tick, time or decor driver.
/// Legacy sessions do not install the optional extended finalizer system.
pub(super) fn install(app:&mut App){
    let active=app.world().contains_resource::<NativeSessionPlay>();
    let v7=std::env::var_os("FOREST_STORY_WIRE_V7").is_some_and(|value|value=="1");
    app.insert_resource(NativeStorySession{active,v7,..default()})
        .add_systems(Update,present.after(native_session_dispatch).after(finish_native_extended_frame).after(native_decor_tick));
}
pub(super) fn begin_session(world:&mut World){
    if world.contains_resource::<NativeStorySession>(){world.resource_scope(|w,mut state:Mut<NativeStorySession>|state.fresh(w,true));}
}
pub(super) fn end_session(world:&mut World){
    if world.contains_resource::<NativeStorySession>(){world.resource_scope(|w,mut state:Mut<NativeStorySession>|state.fresh(w,false));}
}
fn guest_binding(play:&NativeSessionPlay)->Option<(replica::WorldIdentity,u64)>{
    (play.bridge.role()==SessionRole::Guest&&!play.fatal_visual&&play.bridge.fault().is_none())
        .then(||Some((selected_story_world(play)?,play.bridge.guest_session()?))).flatten()
}
/// Bounded opportunistic demand from a genuine current near-village visit.
/// A confirmed exact cached view can become stale as FrostGuest advances;
/// allow a bounded renewal without requiring a fake exit and re-entry. No
/// indefinite retry if the new view never arrives. Map demand is independent.
fn story_transport(world:&mut World,state:&mut NativeStorySession,play:&mut NativeSessionPlay){
    if play.bridge.paged_ground_selected(){
        // Mandatory actual selected auxiliary seals, independent of optional
        // visit/map demand and current visual/HD recovery readiness. This is
        // the one closed-frame call; no second owner tick or scene unlock.
        if play.bridge.role()==SessionRole::Guest{
            let binding=guest_binding(play);if binding!=state.guest_binding{state.clear_view(world);state.world=None;state.last_sequence=None;state.guest_binding=binding;state.clear_visit();}
        }
        if let Some(view)=world.get_resource::<WorldView>(){play.bridge.sync_story_transport(&view.terrain,&view.layout);}
        return;
    }
    if !compact_story_selected(play)&&(!state.v7||play.bridge.extended_world_identity().is_none()){return;}
    if play.bridge.role()==SessionRole::Guest {
        let binding=guest_binding(play);
        if binding!=state.guest_binding {
            state.clear_view(world);state.world=None;state.last_sequence=None;
            state.guest_binding=binding;state.clear_visit();
        }
        let map_interest=world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.guest_story_demand());
        let Some(view)=world.get_resource::<WorldView>()else{return;};
        let foot=play.controls.hud(&play.bridge).ok().and_then(|h|h.confirmed_local_pose)
            .and_then(|p|DVec3::from_array(p.foot_body).try_normalize());
        let current=play.bridge.guest_story_view().is_some();
        let confirmed_visit=if binding.is_some()&&play.history_ready&&play.snow_ready {
            foot.map(|q|{
                // Leave radius exceeds entry radius; missing current pose or
                // snow readiness is NOT a fictitious exit/re-entry expense.
                let near=view.layout.village_near(q,12.);
                match state.visit {
                    Some(old) if view.layout.village_near(q,20.)==Some(old)=>Some(old),
                    _=>near,
                }
            })
        }else{None};
        let now=Instant::now();
        let visit_interest=confirmed_visit.is_some_and(|visit|state.observe_visit(visit,current,now));
        if current{state.visit_until=None;}
        let interested=binding.is_some()&&(map_interest||visit_interest);
        if let Err(e)=play.bridge.set_guest_story_interest(interested){warn!("E248 optional Guest story demand: {e}");return;}
        play.bridge.sync_story_transport(&view.terrain,&view.layout);
        if play.bridge.guest_story_view().is_some(){
            // A response (or exact cached Map read) arrived after this demand.
            // Only confirmed presence can earn the subsequent stale renewal.
            if let Some(visit)=confirmed_visit{state.observe_visit(visit,true,Instant::now());}
            state.visit_until=None;
        }
    }else if play.bridge.role()==SessionRole::Host{
        if let Some(view)=world.get_resource::<WorldView>(){play.bridge.sync_story_transport(&view.terrain,&view.layout);}
    }
}
fn present(world:&mut World){
    world.resource_scope(|world,mut state:Mut<NativeStorySession>|{
        if !world.contains_resource::<NativeSessionPlay>(){state.clear_view(world);return;}
        world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|{
            if !state.active&&!play.bridge.paged_ground_selected(){state.clear_view(world);return;}
            // Selected mandatory paged proof and optional legacy proof work even when decor is temporarily
            // loading or the map is open. It uses only actual owner/frame.
            story_transport(world,&mut state,&mut play);
            // Actual guest poll has now finished. Do not retain a map drawn
            // on the old frontier during PreUpdate for one rendered frame.
            native_interface::guard_guest_map_after_poll(world,&mut play);
            if play.bridge.fault().is_some()||play.bridge.surface().is_none()||!play.history_ready||play.fatal_visual
                ||!world.contains_resource::<GlobalDecorBridge>(){state.clear_view(world);return;}
            let host=play.bridge.story();let guest=play.bridge.guest_story_view();
            // Exact guest FrostGuest binding/frontier view only; own area,
            // prediction or network ACK are not milestones. Stale/absent clears.
            let Some((profile,sequence))=host.map(|s|(s.world(),s.last_source_sequence()))
                .or_else(||guest.map(|s|(s.world(),s.last_source_sequence())))else{state.clear_view(world);return;};
            if state.world!=Some(profile){state.clear_view(world);state.world=Some(profile);state.last_sequence=None;}
            if state.last_sequence.is_some_and(|previous|sequence<previous){
                state.active=false;state.error(world,"unexpected story frontier rollback; new session lifetime required".into());return;
            }
            state.last_sequence=Some(sequence);
            world.resource_scope(|world,decor:Mut<GlobalDecorBridge>|{
                let road_ok=world.get_resource::<NativeDecorRoad>().is_some_and(|r|r.last_error.is_none());
                if decor.status().error.is_some()||!road_ok||decor.applied_presentation().is_none()
                    ||decor.applied_presentation()!=decor.decor().presentation_key(){state.clear_view(world);return;}
                // Existing presenter checks every actual stable root, active
                // scene/slot/LOD and visibility. No extra light from story.
                let result=if let Some(story)=host {
                    state.presenter.get_or_insert_with(||GlobalVillagePresentation::from_confirmed_host(story))
                        .sync_host(world,decor.decor(),story)
                }else if let Some(story)=guest {
                    state.presenter.get_or_insert_with(||GlobalVillagePresentation::from_confirmed_guest(story))
                        .sync_guest(world,decor.decor(),story)
                }else{return;};
                match result {
                    Ok(VillagePresentationTick{active_buildings,warm_cabins,..})=>{
                        state.last_error=None;
                        let counts=(active_buildings,warm_cabins);
                        if state.last_counts!=Some(counts){
                            info!("E248_NATIVE_VILLAGE active_buildings={active_buildings} warm_cabins={warm_cabins} source_sequence={sequence}");
                            state.last_counts=Some(counts);
                        }
                    }
                    Err(e)=>state.error(world,e),
                }
            });
        });
    });
}
