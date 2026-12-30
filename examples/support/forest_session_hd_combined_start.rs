//! Explicit selected V17 or generator-inclusive V19 native role startup. Stage actual original assets
//! before cold checkpoint admission; then install one quarantined owner or
//! one authenticated read-only Guest. No save, grant or simulation here.
use super::*;
use crate::{
    global_extended_checkpoint::{station::StationStage,robot_contact_plane::FrozenRobotTrackProfile},
    global_supply::gas_generator::FrozenGasGeneratorTerms,
    global_extended_owner::{ExtendedSelection,ExtendedSessionOwner,ResearchProfileSource,PreparedStationProfile,GuestHdCombinedTopologyRead},
    global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank,
    preview_world_support::NormalHomebasePlan,
    native_station::{DetachedStationSources,CombinedDetachedStationCheckpointWitness,CombinedStationScene},
    product_startup::ProductInviteTarget,
};
fn selected_terms()->ExtendedSelection{
    ExtendedSelection{industry:true,research:Some(ResearchProfileSource::Balancing),fleet:true,
        progress_stats:true,world_time:true,configured_heat:true}
}
fn selected_checkpoint_extension(generator:Option<FrozenGasGeneratorTerms>)->&'static str{
    if generator.is_some(){global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_GENERATOR_V19_CHECKPOINT_EXTENSION}
    else{global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_V17_CHECKPOINT_EXTENSION}
}
fn generator_sources_ready(world:&World,root:&Path,forest:&save::ForestWorldIdentity,expected:Option<FrozenGasGeneratorTerms>)->bool{
    native_industry_scene::generator_profile_matches(world,forest,expected)
        &&expected.is_none_or(|terms|native_industry_scene::generator_source_ready(world,root,terms))
}
fn validate_invite_target(path:&Path,target:Option<&ProductInviteTarget>)->Result<(),String>{
    match target{
        Some(selected) if selected.revalidate()?==path=>Ok(()),
        Some(_)=>Err("actual selected product invitation target changed".into()),
        None if !private_join_path(path)?.exists()=>Ok(()),
        None=>Err("private combined invitation already exists".into()),
    }
}
pub(super) struct PendingStart{
    request:NativeSessionRequest,plan:NormalHomebasePlan,home:native_homebase::PreparedNormalHomebase,
    sources:DetachedStationSources,profile:PreparedStationProfile,
    forest:save::ForestWorldIdentity,tracks:FrozenRobotTrackProfile,generator:Option<FrozenGasGeneratorTerms>,
    product_invite:bool,paged_ground:bool,direction:DVec3,heading:DVec3,
}
impl PendingStart{
    pub(super) fn prepare(world:&World,root:&Path,plan:&NormalHomebasePlan,direction:DVec3,heading:DVec3,
        expected:&FrozenRobotTrackProfile,request:NativeSessionRequest)->Result<Self,String>{
        Self::prepare_with_generator(world,root,plan,direction,heading,expected,request,None)
    }
    /// Explicit generator candidate. The selected terms come from the
    /// independently pinned source, never a checkpoint, invite, or packet.
    /// A legacy V17 request remains a separate None-only role.
    pub(super) fn prepare_with_generator(world:&World,root:&Path,plan:&NormalHomebasePlan,direction:DVec3,heading:DVec3,
        expected:&FrozenRobotTrackProfile,request:NativeSessionRequest,expected_generator:Option<FrozenGasGeneratorTerms>)->Result<Self,String>{
        Self::prepare_with_generator_and_invite(world,root,plan,direction,heading,expected,request,expected_generator,None)
    }
    /// A future approved Host supplies its actual typed one-use target;
    /// candidate paths retain the historical explicit HOME resolver. No
    /// environment path can substitute for the private product target.
    pub(super) fn prepare_with_generator_and_invite(world:&World,root:&Path,plan:&NormalHomebasePlan,direction:DVec3,heading:DVec3,
        expected:&FrozenRobotTrackProfile,request:NativeSessionRequest,expected_generator:Option<FrozenGasGeneratorTerms>,
        product_invite:Option<&ProductInviteTarget>)->Result<Self,String>{
        Self::prepare_selected_paged(world,root,plan,direction,heading,expected,request,expected_generator,product_invite,false)
    }
    pub(super) fn prepare_selected_paged(world:&World,root:&Path,plan:&NormalHomebasePlan,direction:DVec3,heading:DVec3,
        expected:&FrozenRobotTrackProfile,request:NativeSessionRequest,expected_generator:Option<FrozenGasGeneratorTerms>,
        product_invite:Option<&ProductInviteTarget>,paged_ground:bool)->Result<Self,String>{
        if paged_ground&&expected_generator.is_none(){return Err("paged profile requires independently selected actual generator".into());}
        if product_invite.is_some()&&(expected_generator.is_none()||!matches!(&request,NativeSessionRequest::Host{..})){
            return Err("actual selected product invitation requires generator-inclusive Host".into());
        }
        if let Some(terms)=expected_generator{
            if global_extended_checkpoint::load_verified_generator_terms(root)?!=terms{
                return Err("actual selected V19 generator source/terms differ".into());}
        }
        let local_split=matches!(&request,NativeSessionRequest::LocalSplit{..});
        if matches!(&request,NativeSessionRequest::Solo{..}){return Err("V17 requires Host or Guest".into());}
        if let NativeSessionRequest::LocalSplit{resume}=&request{
            if expected_generator.is_none()||product_invite.is_some()||resume.as_ref().is_some_and(|(path,_)|
                path.extension().and_then(|v|v.to_str())!=Some(if paged_ground{global_extended_checkpoint::PAGED_EXTENDED_LOCAL_SPLIT_EXTENSION}else{global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_LOCAL_SPLIT_CHECKPOINT_EXTENSION})){
                return Err("local split requires typed generator selection and its own private slot".into());
            }
        }
        if let NativeSessionRequest::Host{address,scope,resume,ticket_out}=&request{
            scope.validate_bind(*address)?;
            if resume.as_ref().is_some_and(|(p,_)|p.extension().and_then(|v|v.to_str())!=Some(if paged_ground{global_extended_checkpoint::PAGED_EXTENDED_HOST_EXTENSION}else{selected_checkpoint_extension(expected_generator)})){
                return Err("foreign selected combined Host checkpoint format".into());}
            let path=ticket_out.as_ref().ok_or("V17 Host requires new private invitation output")?;
            validate_invite_target(path,product_invite)?;
        }
        let view=world.resource::<WorldView>();let bank=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("V17 original tree bank missing")?;
        let fleet_bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("V17 original Fleet bank missing")?;
        let tracks=world.get_resource::<native_robots::RobotModels>().and_then(native_robots::RobotModels::selected_source)
            .filter(|s|s.profile()==expected&&s.matches_root(root)).ok_or("V17 original Tracks selection differs")?;
        let save_profile=global_save_adapter::global_save_profile(&view.terrain,&view.layout,SNOW_M)?;
        if local_split&&save_profile.selected_size().is_none(){return Err("local split requires actual selected E289 geometry".into());}
        let story=global_story_settings::load(root)?;
        let start=SessionStart{profile:&save_profile,terrain:&view.terrain,layout:&view.layout,support:&view.support,
            spawn:SessionSpawn{direction,heading,pitch:-0.07,movement_settings:movement_settings()},story_settings:&story,asset_root:root,sandbox:false};
        let profile=ExtendedSessionOwner::prepare_combined_station_profile(&start,selected_terms(),plan,bank,fleet_bank)?
            .with_jetpack_selected(&start)?.with_robot_tracks_selected(&start,tracks)?;
        let profile=match expected_generator{Some(terms)=>profile.with_combined_generator_selected(&start,terms)?,None=>profile};
        let forest=save_profile.identity().clone();
        // The native GLB may still be loading here. Wait for its actual
        // current imported source before admission, never accept None as a
        // substitute for a selected original generator.
        if profile.robot_track_profile()!=Some(expected)||profile.generator_terms()!=expected_generator
            ||expected_generator.is_some()&&!profile.robot_power_enabled()
            ||expected_generator.is_none()&&!generator_sources_ready(world,root,&forest,None){return Err("foreign actual selected combined original domain".into());}
        let sources=DetachedStationSources::prepare(root,world.resource::<AssetServer>(),profile.station_selection().clone(),plan.clone(),&view.terrain,&view.layout)?;
        let home=native_hd_network_activation::prepare_homebase(world,root,plan)?;
        Ok(Self{request,plan:plan.clone(),home,sources,profile,forest,tracks:expected.clone(),generator:expected_generator,product_invite:product_invite.is_some(),paged_ground,direction,heading})
    }
    pub(super) fn refresh(&mut self,world:&World,root:&Path)->Result<bool,String>{
        let view=world.resource::<WorldView>();
        let tracks=world.get_resource::<native_robots::RobotModels>().and_then(native_robots::RobotModels::selected_source)
            .filter(|s|s.profile()==&self.tracks&&s.matches_root(root)&&s.current()).ok_or("actual V17 original Tracks source changed")?;
        if self.profile.robot_track_profile()!=Some(tracks.profile())||self.profile.generator_terms()!=self.generator
            ||self.generator.is_some()&&!self.profile.robot_power_enabled()
            ||self.generator.is_none()&&!generator_sources_ready(world,root,&self.forest,None)||!self.plan.matches(&view.terrain,&view.layout){
            return Err("actual V17 selected original domain changed".into());}
        let wings=self.sources.refresh_through(world,&view.terrain,&view.layout,StationStage::Hangar)?;
        let generator_ready=self.generator.is_none_or(|terms|native_industry_scene::generator_loaded_source_current(world,root,terms));
        Ok(wings&&generator_ready&&native_fleet::originals_ready(world,root)?&&native_robots::RobotModels::matches_support_profile(world,Some(&self.tracks))
            &&native_station::combined_sources_ready(world,&self.plan))
    }
    pub(super) fn finish(self,world:&mut World,root:&Path,remote_breath:bool,remote_tools:bool)->Result<Option<PathBuf>,String>{
        self.finish_with_invite(world,root,remote_breath,remote_tools,None)
    }
    pub(super) fn finish_with_invite(mut self,world:&mut World,root:&Path,remote_breath:bool,remote_tools:bool,
        product_invite:Option<&ProductInviteTarget>)->Result<Option<PathBuf>,String>{
        if self.product_invite!=product_invite.is_some(){return Err("actual combined pending product invitation target differs".into());}
        if !self.refresh(world,root)?||world.contains_resource::<NativeSessionPlay>()||world.contains_resource::<ExtendedSessionOwner>(){
            return Err("actual original V17 start not current or another session exists".into());}
        let Self{request,plan,home,sources,profile,forest,tracks,generator,product_invite:_,paged_ground,direction,heading}=self;
        let local_split=matches!(&request,NativeSessionRequest::LocalSplit{..});
        let (mut play,host,guest,ticket_out)={
            let view=world.resource::<WorldView>();
            let bank=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("actual V17 tree bank missing")?;
            let fleet_bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual V17 Fleet bank missing")?;
            let tracks=world.get_resource::<native_robots::RobotModels>().and_then(native_robots::RobotModels::selected_source)
                .filter(|s|s.profile()==&tracks&&s.matches_root(root)&&s.current()).ok_or("actual V17 Tracks source missing")?;
            let save_profile=global_save_adapter::global_save_profile(&view.terrain,&view.layout,SNOW_M)?;
            if save_profile.identity()!=&forest||home.plan()!=&plan||!bank.matches_root(root)||!fleet_bank.matches_root(root)
                ||profile.generator_terms()!=generator||!generator_sources_ready(world,root,&forest,generator){return Err("actual V17 forest/asset root changed".into());}
            let story=global_story_settings::load(root)?;
            let start=SessionStart{profile:&save_profile,terrain:&view.terrain,layout:&view.layout,support:&view.support,
                spawn:SessionSpawn{direction,heading,pitch:-0.07,movement_settings:movement_settings()},story_settings:&story,asset_root:root,sandbox:false};
            let (mut bridge,host,guest,ticket_out)=match request{
                NativeSessionRequest::Host{address,scope,resume,ticket_out}=>{
                    scope.validate_bind(address)?;
                    let out=ticket_out.ok_or("actual V17 invitation output missing")?;
                    validate_invite_target(&out,product_invite)?;
                    let prepared=match resume{
                        Some((path,minimum))=>{
                            let witness=CombinedDetachedStationCheckpointWitness::new(&sources,world,&view.terrain,&view.layout,&plan)?;
                            match generator{
                                Some(terms) if paged_ground=>ExtendedSessionOwner::resume_selected_paged_hd_combined_generator_host_scoped(&start,&path,address,scope,selected_terms(),&plan,bank,fleet_bank,tracks,None,minimum,&witness,terms)?,
                                Some(terms)=>ExtendedSessionOwner::resume_selected_compact_hd_combined_generator_host_scoped(&start,&path,address,scope,selected_terms(),&plan,bank,fleet_bank,tracks,None,minimum,&witness,terms)?,
                                None=>ExtendedSessionOwner::resume_selected_compact_hd_combined_host_scoped(&start,&path,address,scope,selected_terms(),&plan,bank,fleet_bank,tracks,None,minimum,&witness)?,
                            }
                        },None=>match generator{
                            Some(terms) if paged_ground=>ExtendedSessionOwner::fresh_paged_hd_combined_generator_host_scoped(&start,address,scope,selected_terms(),&plan,bank,fleet_bank,tracks,terms)?,
                            Some(terms)=>ExtendedSessionOwner::fresh_compact_hd_combined_generator_host_scoped(&start,address,scope,selected_terms(),&plan,bank,fleet_bank,tracks,terms)?,
                            None=>ExtendedSessionOwner::fresh_compact_hd_combined_host_scoped(&start,address,scope,selected_terms(),&plan,bank,fleet_bank,tracks)?,
                        },
                    };
                    let fleet=native_fleet::prepare_for_profile(prepared.fleet_profile().ok_or("actual V17 Fleet terms missing")?,direction,heading)?;
                    let (bridge,owner,fleet)=prepared.finish_hd_combined_quarantined(fleet,root,fleet_bank)?.into_quarantined();
                    let station=CombinedStationScene::prepare_host(world,root,&plan,&bridge,&owner)?;
                    (bridge,Some((owner,fleet,station)),None,Some(out))
                },NativeSessionRequest::LocalSplit{resume}=>{
                    let terms=generator.ok_or("actual local split generator profile missing")?;
                    if save_profile.selected_size().is_none(){return Err("actual local split selected size unavailable".into());}
                    let prepared=match resume{
                        Some((path,minimum))=>{
                            let witness=CombinedDetachedStationCheckpointWitness::new(&sources,world,&view.terrain,&view.layout,&plan)?;
                            if paged_ground{ExtendedSessionOwner::resume_selected_paged_hd_combined_local_split_host(&start,&path,selected_terms(),&plan,bank,fleet_bank,tracks,None,minimum,&witness,terms)?}
                            else{ExtendedSessionOwner::resume_selected_compact_hd_combined_local_split_host(&start,&path,selected_terms(),&plan,bank,fleet_bank,tracks,None,minimum,&witness,terms)?}
                        },None if paged_ground=>ExtendedSessionOwner::fresh_paged_hd_combined_local_split_host(&start,selected_terms(),&plan,bank,fleet_bank,tracks,terms)?,
                        None=>ExtendedSessionOwner::fresh_compact_hd_combined_local_split_host(&start,selected_terms(),&plan,bank,fleet_bank,tracks,terms)?,
                    };
                    let fleet=native_fleet::prepare_for_profile(prepared.fleet_profile().ok_or("actual local split Fleet terms missing")?,direction,heading)?;
                    let (bridge,owner,fleet)=prepared.finish_hd_combined_quarantined(fleet,root,fleet_bank)?.into_quarantined();
                    let station=CombinedStationScene::prepare_host(world,root,&plan,&bridge,&owner)?;
                    (bridge,Some((owner,fleet,station)),None,None)
                },NativeSessionRequest::Guest{ticket}=>{
                    let (mut bridge,terms)=match generator{
                        Some(terms) if paged_ground=>ExtendedSessionOwner::join_paged_hd_combined_generator_guest(&start,ticket,selected_terms(),&plan,bank,fleet_bank,tracks,terms)?,
                        Some(terms)=>ExtendedSessionOwner::join_compact_hd_combined_generator_guest(&start,ticket,selected_terms(),&plan,bank,fleet_bank,tracks,terms)?,
                        None=>ExtendedSessionOwner::join_compact_hd_combined_guest(&start,ticket,selected_terms(),&plan,bank,fleet_bank,tracks)?,
                    };
                    bridge.enable_guest_world_time_replication()?;
                    (bridge,None,Some(terms),None)
                },NativeSessionRequest::Solo{..}=>return Err("V17 has no Solo route".into()),
            };
            let (id,plan_bytes,tree_tag)=bridge.hd_network_scene_selection().ok_or("actual V17 original scene missing")?;
            let (_,station_bytes,_)=bridge.hd_combined_network_terms().ok_or("actual V17 combined terms missing")?;
            let generator_bytes=generator.map(FrozenGasGeneratorTerms::frozen_identity_bytes).transpose()?;
            if let Some(target)=product_invite{
                let size=save_profile.selected_size().ok_or("actual selected product Host size missing")?;
                target.check_selected_world(size,save_profile.identity().seed,id.profile)?;
            }
            if bridge.local_split_selected()!=local_split||bridge.paged_ground_selected()!=paged_ground||bridge.hd_combined_generator_terms()!=generator_bytes.as_deref()||!bridge.hd_network_quarantined()||!bridge.industry_topology_selected()||!bridge.fleet_pose_capability()
                ||bridge.network_world()!=Some(id)||bridge.extended_world_identity()!=Some(id)||bank.profile_tag()!=Some(tree_tag)
                ||plan_bytes!=plan.frozen_selection_bytes().as_slice()||station_bytes!=profile.station_selection().frozen_bytes()
                ||host.as_ref().is_some_and(|(o,_,_)|o.world_identity()!=id||o.hd_network_scene_selection()!=Some((plan_bytes,tree_tag))
                    ||!o.combined_station_industry_enabled()||!o.storage_power_enabled()||!o.jetpack_selected()||o.generator_terms()!=generator
                    ||generator.is_some()&&!o.robot_power_enabled()
                    ||o.robot_track_profile()!=Some(tracks.profile())||o.station_selection().is_none_or(|s|s.frozen_bytes()!=station_bytes))
                ||guest.as_ref().is_some_and(|t|t.world()!=id||t.robot_track_profile()!=tracks.profile()||t.station_selection().frozen_bytes()!=station_bytes
                    ||t.generator_terms()!=generator)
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

#[cfg(test)]
mod source_tests{
    use super::*;
    #[test]
    fn original_v17_and_selected_generator_v19_never_share_slot_codec(){
        let terms=FrozenGasGeneratorTerms::from_toml(include_str!("../../assets/forest-gas-generator.toml")).unwrap();
        let old=selected_checkpoint_extension(None);
        let selected=selected_checkpoint_extension(Some(terms));
        assert_eq!(old,global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_V17_CHECKPOINT_EXTENSION);
        assert_eq!(selected,global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_GENERATOR_V19_CHECKPOINT_EXTENSION);
        assert_ne!(old,selected);
        let local=global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_LOCAL_SPLIT_CHECKPOINT_EXTENSION;
        assert_ne!(local,old);assert_ne!(local,selected);
    }
}
