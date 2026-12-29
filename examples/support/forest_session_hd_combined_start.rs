//! Explicit selected V17 native role startup. Stage actual original assets
//! before cold checkpoint admission; then install one quarantined owner or
//! one authenticated read-only Guest. No save, grant or simulation here.
use super::*;
use crate::{
    global_extended_checkpoint::{station::StationStage,robot_contact_plane::FrozenRobotTrackProfile},
    global_extended_owner::{ExtendedSelection,ExtendedSessionOwner,ResearchProfileSource,PreparedStationProfile,GuestHdCombinedTopologyRead},
    global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank,
    preview_world_support::NormalHomebasePlan,
    native_station::{DetachedStationSources,CombinedDetachedStationCheckpointWitness,CombinedStationScene},
};
fn selected_terms()->ExtendedSelection{
    ExtendedSelection{industry:true,research:Some(ResearchProfileSource::Balancing),fleet:true,
        progress_stats:true,world_time:true,configured_heat:true}
}
pub(super) struct PendingStart{
    request:NativeSessionRequest,plan:NormalHomebasePlan,home:native_homebase::PreparedNormalHomebase,
    sources:DetachedStationSources,profile:PreparedStationProfile,
    forest:save::ForestWorldIdentity,tracks:FrozenRobotTrackProfile,direction:DVec3,heading:DVec3,
}
impl PendingStart{
    pub(super) fn prepare(world:&World,root:&Path,plan:&NormalHomebasePlan,direction:DVec3,heading:DVec3,
        expected:&FrozenRobotTrackProfile,request:NativeSessionRequest)->Result<Self,String>{
        if matches!(&request,NativeSessionRequest::Solo{..}){return Err("V17 requires Host or Guest".into());}
        if let NativeSessionRequest::Host{address,scope,resume,ticket_out}=&request{
            scope.validate_bind(*address)?;
            if resume.as_ref().is_some_and(|(p,_)|p.extension().and_then(|v|v.to_str())!=Some(global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_V17_CHECKPOINT_EXTENSION)){
                return Err("foreign V17 Host checkpoint format".into());}
            let path=ticket_out.as_ref().ok_or("V17 Host requires new private invitation output")?;
            if private_join_path(path)?.exists(){return Err("private V17 invitation already exists".into());}
        }
        let view=world.resource::<WorldView>();let bank=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("V17 original tree bank missing")?;
        let fleet_bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("V17 original Fleet bank missing")?;
        let tracks=world.get_resource::<native_robots::RobotModels>().and_then(native_robots::RobotModels::selected_source)
            .filter(|s|s.profile()==expected&&s.matches_root(root)).ok_or("V17 original Tracks selection differs")?;
        let save_profile=global_save_adapter::global_save_profile(&view.terrain,&view.layout,SNOW_M)?;
        let story=global_story_settings::load(root)?;
        let start=SessionStart{profile:&save_profile,terrain:&view.terrain,layout:&view.layout,support:&view.support,
            spawn:SessionSpawn{direction,heading,pitch:-0.07,movement_settings:movement_settings()},story_settings:&story,asset_root:root,sandbox:false};
        let profile=ExtendedSessionOwner::prepare_combined_station_profile(&start,selected_terms(),plan,bank,fleet_bank)?
            .with_jetpack_selected(&start)?.with_robot_tracks_selected(&start,tracks)?;
        let forest=save_profile.identity().clone();
        if profile.robot_track_profile()!=Some(expected)||profile.generator_terms().is_some()
            ||!native_industry_scene::generator_profile_matches(world,&forest,None){return Err("foreign actual V17 original domain selection".into());}
        let sources=DetachedStationSources::prepare(root,world.resource::<AssetServer>(),profile.station_selection().clone(),plan.clone(),&view.terrain,&view.layout)?;
        let home=native_hd_network_activation::prepare_homebase(world,root,plan)?;
        Ok(Self{request,plan:plan.clone(),home,sources,profile,forest,tracks:expected.clone(),direction,heading})
    }
    pub(super) fn refresh(&mut self,world:&World,root:&Path)->Result<bool,String>{
        let view=world.resource::<WorldView>();
        let tracks=world.get_resource::<native_robots::RobotModels>().and_then(native_robots::RobotModels::selected_source)
            .filter(|s|s.profile()==&self.tracks&&s.matches_root(root)&&s.current()).ok_or("actual V17 original Tracks source changed")?;
        if self.profile.robot_track_profile()!=Some(tracks.profile())||self.profile.generator_terms().is_some()
            ||!native_industry_scene::generator_profile_matches(world,&self.forest,None)||!self.plan.matches(&view.terrain,&view.layout){
            return Err("actual V17 selected original domain changed".into());}
        let wings=self.sources.refresh_through(world,&view.terrain,&view.layout,StationStage::Hangar)?;
        Ok(wings&&native_fleet::originals_ready(world,root)?&&native_robots::RobotModels::matches_support_profile(world,Some(&self.tracks))
            &&native_station::combined_sources_ready(world,&self.plan))
    }
    pub(super) fn finish(mut self,world:&mut World,root:&Path,remote_breath:bool,remote_tools:bool)->Result<Option<PathBuf>,String>{
        if !self.refresh(world,root)?||world.contains_resource::<NativeSessionPlay>()||world.contains_resource::<ExtendedSessionOwner>(){
            return Err("actual original V17 start not current or another session exists".into());}
        let Self{request,plan,home,sources,profile,forest,tracks,direction,heading}=self;
        let (mut play,host,guest,ticket_out)={
            let view=world.resource::<WorldView>();
            let bank=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("actual V17 tree bank missing")?;
            let fleet_bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual V17 Fleet bank missing")?;
            let tracks=world.get_resource::<native_robots::RobotModels>().and_then(native_robots::RobotModels::selected_source)
                .filter(|s|s.profile()==&tracks&&s.matches_root(root)&&s.current()).ok_or("actual V17 Tracks source missing")?;
            let save_profile=global_save_adapter::global_save_profile(&view.terrain,&view.layout,SNOW_M)?;
            if save_profile.identity()!=&forest||home.plan()!=&plan||!bank.matches_root(root)||!fleet_bank.matches_root(root){return Err("actual V17 forest/asset root changed".into());}
            let story=global_story_settings::load(root)?;
            let start=SessionStart{profile:&save_profile,terrain:&view.terrain,layout:&view.layout,support:&view.support,
                spawn:SessionSpawn{direction,heading,pitch:-0.07,movement_settings:movement_settings()},story_settings:&story,asset_root:root,sandbox:false};
            let (mut bridge,host,guest,ticket_out)=match request{
                NativeSessionRequest::Host{address,scope,resume,ticket_out}=>{
                    scope.validate_bind(address)?;
                    let out=ticket_out.ok_or("actual V17 invitation output missing")?;
                    if private_join_path(&out)?.exists(){return Err("V17 invitation output already exists".into());}
                    let prepared=match resume{
                        Some((path,minimum))=>{
                            let witness=CombinedDetachedStationCheckpointWitness::new(&sources,world,&view.terrain,&view.layout,&plan)?;
                            ExtendedSessionOwner::resume_selected_compact_hd_combined_host_scoped(&start,&path,address,scope,selected_terms(),&plan,bank,fleet_bank,tracks,None,minimum,&witness)?
                        },None=>ExtendedSessionOwner::fresh_compact_hd_combined_host_scoped(&start,address,scope,selected_terms(),&plan,bank,fleet_bank,tracks)?,
                    };
                    let fleet=native_fleet::prepare_for_profile(prepared.fleet_profile().ok_or("actual V17 Fleet terms missing")?,direction,heading)?;
                    let (bridge,owner,fleet)=prepared.finish_hd_combined_quarantined(fleet,root,fleet_bank)?.into_quarantined();
                    let station=CombinedStationScene::prepare_host(world,root,&plan,&bridge,&owner)?;
                    (bridge,Some((owner,fleet,station)),None,Some(out))
                },NativeSessionRequest::Guest{ticket}=>{
                    let (mut bridge,terms)=ExtendedSessionOwner::join_compact_hd_combined_guest(&start,ticket,selected_terms(),&plan,bank,fleet_bank,tracks)?;
                    bridge.enable_guest_world_time_replication()?;
                    (bridge,None,Some(terms),None)
                },NativeSessionRequest::Solo{..}=>return Err("V17 has no Solo route".into()),
            };
            let (id,plan_bytes,tree_tag)=bridge.hd_network_scene_selection().ok_or("actual V17 original scene missing")?;
            let (_,station_bytes,_)=bridge.hd_combined_network_terms().ok_or("actual V17 combined terms missing")?;
            if !bridge.hd_network_quarantined()||!bridge.industry_topology_selected()||!bridge.fleet_pose_capability()
                ||bridge.network_world()!=Some(id)||bridge.extended_world_identity()!=Some(id)||bank.profile_tag()!=Some(tree_tag)
                ||plan_bytes!=plan.frozen_selection_bytes().as_slice()||station_bytes!=profile.station_selection().frozen_bytes()
                ||host.as_ref().is_some_and(|(o,_,_)|o.world_identity()!=id||o.hd_network_scene_selection()!=Some((plan_bytes,tree_tag))
                    ||!o.combined_station_industry_enabled()||!o.storage_power_enabled()||!o.jetpack_selected()||o.generator_terms().is_some()
                    ||o.robot_track_profile()!=Some(tracks.profile())||o.station_selection().is_none_or(|s|s.frozen_bytes()!=station_bytes))
                ||guest.as_ref().is_some_and(|t|t.world()!=id||t.robot_track_profile()!=tracks.profile()||t.station_selection().frozen_bytes()!=station_bytes)
                ||(bridge.role()==SessionRole::Host)!=host.is_some()||(bridge.role()==SessionRole::Guest)!=guest.is_some(){
                return Err("actual V17 constructed source/role differs".into());}
            bridge.enable_guest_equipment_v10()?;
            if remote_breath{bridge.enable_remote_host_breath_v11()?;}
            if remote_tools{bridge.enable_remote_host_tools_v13()?;}
            let controls=GlobalSessionControls::attach(&start,&bridge)?;
            let mut play=NativeSessionPlay::from_pair(controls,bridge,root,&view.terrain,&view.layout,&story,true,Some(&plan))?;
            play.normal_tree_tag=Some(tree_tag);
            (play,host,guest,ticket_out)
        };
        // Cold Host stages actual detached restored body, not the configured
        // initial spawn. The read-only Guest uses its real Welcome later.
        if play.bridge.role()==SessionRole::Host{
            let body=play.bridge.runtime().movement();let foot=body.foot_body();let dir=foot.try_normalize().ok_or("actual V17 restored foot missing")?;
            let heading=body.heading();let pose=play.bridge.runtime().camera();let frame={let view=world.resource::<WorldView>();
                let radial=view.support.support_radius(&view.terrain,dir).map_or(foot,|r|dir*r);LocalFrame::from_radial(radial,dir)?};
            {let mut stream=world.resource_mut::<GlobalStreamRender>();stream.request_snow_pair_reset();stream.set_frame(frame);stream.set_observers(&[dir])?;
                play.refresh_resident_frost(&stream)?;}
            {let mut pilot=world.resource_mut::<Pilot>();pilot.dir=dir;pilot.heading=heading;pilot.pitch=pose.forward.dot(dir).clamp(-1.,1.).asin();
                pilot.frame=frame;pilot.distance=0.;pilot.captured=false;}
            let camera=Transform::from_translation(frame.body_to_local(pose.origin_body).as_vec3())
                .looking_to(frame.vector_to_local(pose.forward).as_vec3(),frame.vector_to_local(pose.up).as_vec3());
            let mut q=world.query_filtered::<&mut Transform,With<GlobalCamera>>();*q.single_mut(world).map_err(|_|"actual single V17 camera missing")?=camera;
        }else{
            let mut stream=world.resource_mut::<GlobalStreamRender>();stream.request_snow_pair_reset();play.refresh_resident_frost(&stream)?;
        }
        world.insert_resource(play);
        if let Some((owner,fleet,station))=host{
            let id=owner.world_identity();world.insert_resource(owner);
            native_hd_network_activation::bind_prepared_scene(world,home)?;
            native_fleet::attach_prepared(world,fleet,id)?;
            world.insert_resource(station);
            native_industry_runtime::bind_combined_home(world)?;
        }else if let Some(terms)=guest{
            native_fleet::take_dormant_hd_guest_catalog(world)?;
            let station={let p=world.resource::<NativeSessionPlay>();CombinedStationScene::prepare_guest(world,root,&plan,&p.bridge,&terms)?};
            let read={let p=world.resource::<NativeSessionPlay>();GuestHdCombinedTopologyRead::new(&terms,&p.bridge)?};
            native_hd_network_activation::bind_prepared_scene(world,home)?;
            native_fleet::attach_hd_combined_guest(world,&terms)?;
            world.insert_resource(station);world.insert_resource(read);
            world.insert_resource(native_hd_combined_activation::CombinedGuestTerms(terms));
        }else{return Err("actual V17 role disappeared".into());}
        world.insert_resource(native_industry_scene::CombinedIndustryScene::default());
        Ok(ticket_out)
    }
}
