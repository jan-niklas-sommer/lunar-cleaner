//! E248 native read-only village awakening, bound to the actual Solo/Host
//! story owner and its currently published E244 building roots. No new clock,
//! progress region, save, payment or guest inference.
use super::*;
use global_village_presentation::{GlobalVillagePresentation,VillagePresentationTick};
use progression::ProgressWorldId;

#[derive(Resource,Default)]
struct NativeStorySession {
    active:bool, world:Option<ProgressWorldId>, last_sequence:Option<u64>,
    presenter:Option<GlobalVillagePresentation>,last_counts:Option<(usize,usize)>,last_error:Option<String>,
}
impl NativeStorySession {
    fn clear_view(&mut self,world:&mut World){
        if let Some(mut presenter)=self.presenter.take(){presenter.clear(world);}
        self.last_counts=None;
    }
    fn fresh(&mut self,world:&mut World,active:bool){self.clear_view(world);*self=Self{active,..default()};}
    fn error(&mut self,world:&mut World,message:String){
        self.clear_view(world);
        if self.last_error.as_ref()!=Some(&message){warn!("E248 native village presentation waiting: {message}");self.last_error=Some(message);}
    }
}
/// Install once on the unified native session entry. Update after the actual
/// decorated roots and story receipt callbacks; transforms/light visibility
/// are then propagated normally in PostUpdate. No second decor driver.
pub(super) fn install(app:&mut App){
    let active=app.world().contains_resource::<NativeSessionPlay>();
    app.insert_resource(NativeStorySession{active,..default()})
        .add_systems(Update,present.after(native_session_dispatch).after(native_decor_tick));
}
pub(super) fn begin_session(world:&mut World){
    if world.contains_resource::<NativeStorySession>(){world.resource_scope(|w,mut state:Mut<NativeStorySession>|state.fresh(w,true));}
}
pub(super) fn end_session(world:&mut World){
    if world.contains_resource::<NativeStorySession>(){world.resource_scope(|w,mut state:Mut<NativeStorySession>|state.fresh(w,false));}
}
fn present(world:&mut World){
    world.resource_scope(|world,mut state:Mut<NativeStorySession>|{
        if !state.active||!world.contains_resource::<NativeSessionPlay>()||!world.contains_resource::<GlobalDecorBridge>(){
            state.clear_view(world);return;
        }
        world.resource_scope(|world,play:Mut<NativeSessionPlay>|{
            // Current native transport has no authenticated story view lane.
            // Guest frost/area/pose are not a village milestone proof.
            if play.bridge.role()==SessionRole::Guest||play.bridge.fault().is_some()||play.bridge.surface().is_none()
                ||!play.history_ready||play.fatal_visual{state.clear_view(world);return;}
            let Some(story)=play.bridge.story()else{state.clear_view(world);return;};
            let profile=story.world();let sequence=story.last_source_sequence();
            if state.world!=Some(profile){state.clear_view(world);state.world=Some(profile);state.last_sequence=None;}
            if state.last_sequence.is_some_and(|previous|sequence<previous){
                state.active=false;state.error(world,"unexpected story frontier rollback; new session lifetime required".into());return;
            }
            state.last_sequence=Some(sequence);
            world.resource_scope(|world,decor:Mut<GlobalDecorBridge>|{
                let road_ok=world.get_resource::<NativeDecorRoad>().is_some_and(|r|r.last_error.is_none());
                if decor.status().error.is_some()||!road_ok||decor.applied_presentation().is_none()
                    ||decor.applied_presentation()!=decor.decor().presentation_key(){
                    state.clear_view(world);return;
                }
                // Do not wait for an entire newly streaming radius. The real
                // active old LOD is still verified while a replacement is
                // pending. The existing presenter checks every stable root,
                // active scene, base slot, ID/LOD and actual visibility.
                let presenter=state.presenter.get_or_insert_with(||GlobalVillagePresentation::from_confirmed_host(story));
                match presenter.sync_host(world,decor.decor(),story){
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
