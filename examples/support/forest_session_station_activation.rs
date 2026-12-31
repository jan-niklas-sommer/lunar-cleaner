//! E268 actual selected normal station/Fleet quarantine. Source preparation
//! holds only actual original asset handles and the one immutable profile;
//! the sole later owner remains unable to simulate until one real release.
use super::*;
use crate::global_extended_owner::{ExtendedSelection,ExtendedSessionOwner,PreparedStationProfile,ResearchProfileSource,StationActivationGuard,StationActivationProof};
use crate::global_extended_checkpoint::station::{StationAuthorityRead,StationStage};
use crate::global_extended_checkpoint::robot_contact_plane::FrozenRobotTrackProfile;
use crate::global_supply::gas_generator::FrozenGasGeneratorTerms;
use crate::global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank;
use crate::native_station::{CombinedDetachedStationCheckpointWitness,CombinedLiveStationCheckpointWitness,DetachedStationCheckpointWitness,DetachedStationSources,NativeStationInspection,NativeStationPaidReady};
use crate::preview_world_support::NormalHomebasePlan;

pub(super) struct PendingStationSource{profile:PreparedStationProfile,sources:DetachedStationSources,home:native_homebase::PreparedNormalHomebase,
    resume:Option<(PathBuf,u64)>,compact_station:bool,combined_industry:bool,
    expected_save:global_save_adapter::GlobalSaveProfile,expected_start:(DVec3,DVec3)}
fn generator_sources_ready(world:&World,root:&Path,forest:&save::ForestWorldIdentity,expected:Option<FrozenGasGeneratorTerms>)->bool{
    native_industry_scene::generator_profile_matches(world,forest,expected)
        &&expected.is_none_or(|terms|native_industry_scene::generator_source_ready(world,root,terms))
}
impl PendingStationSource{
    pub(super) fn prepare(world:&World,root:&Path,plan:&NormalHomebasePlan,direction:DVec3,heading:DVec3,configured_heat:bool,
        resume:Option<(PathBuf,u64)>)->Result<Self,String>{
        Self::prepare_selected(world,root,plan,direction,heading,configured_heat,false,resume)
    }
    /// Explicit Compact selection, using precisely the same original station,
    /// original model banks and detached proof source as legacy V5. Never
    /// infer storage from a filename or retry the other loader on failure.
    pub(super) fn prepare_selected(world:&World,root:&Path,plan:&NormalHomebasePlan,direction:DVec3,heading:DVec3,
        configured_heat:bool,compact_station:bool,resume:Option<(PathBuf,u64)>)->Result<Self,String>{
        Self::prepare_selected_profile(world,root,plan,direction,heading,configured_heat,compact_station,false,resume)
    }
    /// A separately selected combined station profile. The exact immutable
    /// original model and economy terms remain in the SAME prepared owner.
    /// Industry readiness/restore/publication cannot use the V5 witness.
    pub(super) fn prepare_selected_profile(world:&World,root:&Path,plan:&NormalHomebasePlan,direction:DVec3,heading:DVec3,
        configured_heat:bool,compact_station:bool,combined_industry:bool,resume:Option<(PathBuf,u64)>)->Result<Self,String>{
        Self::prepare_selected_profile_with_jetpack(world,root,plan,direction,heading,configured_heat,compact_station,combined_industry,false,resume)
    }
    pub(super) fn prepare_selected_profile_with_jetpack(world:&World,root:&Path,plan:&NormalHomebasePlan,direction:DVec3,heading:DVec3,
        configured_heat:bool,compact_station:bool,combined_industry:bool,jetpack:bool,resume:Option<(PathBuf,u64)>)->Result<Self,String>{
        Self::prepare_selected_profile_with_robot_tracks(world,root,plan,direction,heading,configured_heat,compact_station,combined_industry,jetpack,None,resume)
    }
    /// A distinct actual immutable selected Compact V7 Solo track source.
    /// Same original Station preparation and pending owner, not a second
    /// scene. Missing/foreign support selection never falls back to V7.
    pub(super) fn prepare_selected_profile_with_robot_tracks(world:&World,root:&Path,plan:&NormalHomebasePlan,direction:DVec3,heading:DVec3,
        configured_heat:bool,compact_station:bool,combined_industry:bool,jetpack:bool,expected_tracks:Option<&FrozenRobotTrackProfile>,resume:Option<(PathBuf,u64)>)->Result<Self,String>{
        Self::prepare_selected_profile_with_generator(world,root,plan,direction,heading,configured_heat,compact_station,combined_industry,jetpack,expected_tracks,None,resume)
    }
    pub(super) fn prepare_selected_profile_with_generator(world:&World,root:&Path,plan:&NormalHomebasePlan,direction:DVec3,heading:DVec3,
        configured_heat:bool,compact_station:bool,combined_industry:bool,jetpack:bool,expected_tracks:Option<&FrozenRobotTrackProfile>,
        expected_generator:Option<FrozenGasGeneratorTerms>,resume:Option<(PathBuf,u64)>)->Result<Self,String>{
        Self::prepare_selected_profile_paged(world,root,plan,direction,heading,configured_heat,compact_station,combined_industry,jetpack,expected_tracks,expected_generator,resume,false)
    }
    pub(super) fn prepare_selected_profile_paged(world:&World,root:&Path,plan:&NormalHomebasePlan,direction:DVec3,heading:DVec3,
        configured_heat:bool,compact_station:bool,combined_industry:bool,jetpack:bool,expected_tracks:Option<&FrozenRobotTrackProfile>,
        expected_generator:Option<FrozenGasGeneratorTerms>,resume:Option<(PathBuf,u64)>,paged_ground:bool)->Result<Self,String>{
        if paged_ground&&expected_generator.is_none(){return Err("paged station Solo requires actual selected generator source".into());}
        if expected_generator.is_some()&&(!configured_heat||!compact_station||!combined_industry||!jetpack||expected_tracks.is_none()){
            return Err("selected original generator needs Compact Combined Tracks V7 Solo".into());}
        if expected_tracks.is_some()&&(!configured_heat||!compact_station||!combined_industry||!jetpack){return Err("selected original robot tracks need Compact Combined V7 Solo".into());}
        if expected_tracks.is_none()&&!native_robots::RobotModels::matches_support_profile(world,None){return Err("unselected original station cannot use selected robot tracks".into());}
        let extension=if paged_ground{global_extended_checkpoint::PAGED_EXTENDED_SOLO_EXTENSION}else if compact_station{global_extended_checkpoint::COMPACT_EXTENDED_CHECKPOINT_EXTENSION}
            else{global_checkpoint::GLOBAL_CHECKPOINT_EXTENSION};
        if resume.as_ref().is_some_and(|(path,_)|path.extension().and_then(|v|v.to_str())!=Some(extension)){
            return Err("selected original station restore requires its exact explicit storage format".into());
        }
        let view=world.resource::<WorldView>();let bank=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("actual HD tree bank missing")?;
        let fleet_bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual HD Fleet bank missing")?;
        let expected_save=global_save_adapter::global_save_profile(&view.terrain,&view.layout,SNOW_M)?;
        let story=global_story_settings::load(root)?;
        // Historical frozen start is the plan identity, not the physical V2
        // fresh foot or parked-car position. The actual owner places a fresh
        // foot at the proven entrance; restored movement is never relocated.
        let start=SessionStart{profile:&expected_save,terrain:&view.terrain,layout:&view.layout,support:&view.support,
            spawn:SessionSpawn{direction,heading,pitch:-0.07,movement_settings:movement_settings()},story_settings:&story,asset_root:root,sandbox:false};
        let select=ExtendedSelection{industry:combined_industry,research:Some(ResearchProfileSource::Balancing),fleet:true,progress_stats:true,world_time:true,configured_heat};
        let profile=if combined_industry{ExtendedSessionOwner::prepare_combined_station_profile(&start,select,plan,bank,fleet_bank)?}
            else{ExtendedSessionOwner::prepare_station_profile(&start,select,plan,bank,fleet_bank)?};
        let profile=if jetpack{profile.with_jetpack_selected(&start)?}else{profile};
        let profile=if let Some(expected)=expected_tracks{
            // Source token is already verified and owned by the one native
            // model bank. Actual loaded ten-shoe import readiness is awaited
            // below, never manufactured by constructing a profile token.
            let source=world.get_resource::<native_robots::RobotModels>().and_then(native_robots::RobotModels::selected_source)
                .filter(|s|s.profile()==expected&&s.matches_root(root)).ok_or("actual selected robot track source differs")?;
            profile.with_robot_tracks_selected(&start,source)?
        }else{profile};
        let profile=if expected_generator.is_some(){profile.with_generator_selected(&start)?}else{profile};
        let profile=if paged_ground{profile.with_paged_ground_selected(&start)?}else{profile};
        let expected_forest=start.profile.identity();
        if profile.combined_station_industry_enabled()!=combined_industry||profile.robot_track_profile()!=expected_tracks||profile.generator_terms()!=expected_generator
            ||expected_generator.is_none()&&!native_industry_scene::generator_profile_matches(world,expected_forest,None){
            return Err("selected original station/industry/robot tracks/generator profile differs".into());}
        let sources=DetachedStationSources::prepare(root,world.resource::<AssetServer>(),profile.station_selection().clone(),plan.clone(),&view.terrain,&view.layout)?;
        let home=native_homebase::PreparedNormalHomebase::prepare(root,world.resource::<AssetServer>(),plan.clone())?;
        Ok(Self{profile,sources,home,resume,compact_station,combined_industry,expected_save,expected_start:(direction,heading)})
    }
    pub(super) fn save_profile(&self)->&global_save_adapter::GlobalSaveProfile{&self.expected_save}
    pub(super) fn robot_power_enabled(&self)->bool{self.profile.robot_power_enabled()}
    pub(super) fn robot_track_profile(&self)->Option<&FrozenRobotTrackProfile>{self.profile.robot_track_profile()}
    pub(super) fn generator_terms(&self)->Option<FrozenGasGeneratorTerms>{self.profile.generator_terms()}
    pub(super) fn refresh(&mut self,world:&World,root:&Path)->Result<bool,String>{
        let expected=self.profile.robot_track_profile();
        if let Some(expected)=expected{
            if world.get_resource::<native_robots::RobotModels>().and_then(native_robots::RobotModels::selected_source).is_none_or(|s|s.profile()!=expected){
                return Err("selected actual original robot track source invalid or replaced".into());}
        }else if !native_robots::RobotModels::matches_support_profile(world,None){return Err("foreign selected robot track bank in legacy Station".into());}
        if self.generator_terms().is_none()&&!native_industry_scene::generator_profile_matches(world,self.expected_save.identity(),None){
            return Err("foreign selected generator in historical Station".into());}
        let generator_ready=generator_sources_ready(world,root,self.expected_save.identity(),self.generator_terms());
        let view=world.resource::<WorldView>();
        // Preload both immutable originals. Unsuitable unpurchased wing
        // terrain remains a later genuine denied quote, not a Base save veto.
        let sides=self.sources.refresh_through(world,&view.terrain,&view.layout,StationStage::Hangar)?;
        Ok(sides&&generator_ready&&native_fleet::originals_ready(world,root)?&&native_robots::RobotModels::matches_support_profile(world,expected)
            &&(!self.combined_industry||native_station::combined_sources_ready(world,self.home.plan())))
    }
    pub(super) fn finish(self,world:&World,root:&Path,plan:&NormalHomebasePlan,direction:DVec3,heading:DVec3)->Result<PreparedNativeStation,String>{
        let Self{profile,sources,home,resume,compact_station,combined_industry,expected_save,expected_start}=self;
        let expected_tracks=profile.robot_track_profile().cloned();let expected_generator=profile.generator_terms();
        let view=world.resource::<WorldView>();let bank=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("actual HD tree bank missing")?;
        let fleet_bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual HD Fleet bank missing")?;
        if !native_fleet::originals_ready(world,root)?||!bank.matches_root(root)||home.plan()!=plan
            ||profile.combined_station_industry_enabled()!=combined_industry
            ||!native_robots::RobotModels::matches_support_profile(world,expected_tracks.as_ref())
            ||!generator_sources_ready(world,root,expected_save.identity(),expected_generator)
            ||combined_industry&&!native_station::combined_sources_ready(world,plan){return Err("actual selected station sources differ".into());}
        let save_profile=global_save_adapter::global_save_profile(&view.terrain,&view.layout,SNOW_M)?;
        if save_profile!=expected_save||(direction,heading)!=expected_start{
            return Err("actual prepared station world recipe or frozen start changed".into());}
        let story=global_story_settings::load(root)?;
        let start=SessionStart{profile:&save_profile,terrain:&view.terrain,layout:&view.layout,support:&view.support,
            spawn:SessionSpawn{direction,heading,pitch:-0.07,movement_settings:movement_settings()},story_settings:&story,asset_root:root,sandbox:false};
        let prepared=match resume{
            Some((path,minimum))=>{
                if combined_industry{
                    let witness=CombinedDetachedStationCheckpointWitness::new(&sources,world,&view.terrain,&view.layout,plan)?;
                    if compact_station{ExtendedSessionOwner::resume_selected_compact_station_solo_prepared(&start,&path,profile,bank,fleet_bank,minimum,&witness)?}
                    else{ExtendedSessionOwner::resume_selected_station_solo_prepared(&start,&path,profile,bank,fleet_bank,minimum,&witness)?}
                }else{
                    let witness=DetachedStationCheckpointWitness{sources:&sources,world,terrain:&view.terrain,layout:&view.layout};
                    if compact_station{ExtendedSessionOwner::resume_selected_compact_station_solo_prepared(&start,&path,profile,bank,fleet_bank,minimum,&witness)?}
                    else{ExtendedSessionOwner::resume_selected_station_solo_prepared(&start,&path,profile,bank,fleet_bank,minimum,&witness)?}
                }
            },
            None if compact_station=>ExtendedSessionOwner::fresh_compact_station_solo_prepared(&start,profile,bank,fleet_bank)?,
            None=>ExtendedSessionOwner::fresh_station_solo_prepared(&start,profile,bank,fleet_bank)?,
        };
        let fleet_profile=prepared.fleet_profile().ok_or("actual station Fleet profile missing")?;
        let generation_v2=save_profile.selected_size().is_some_and(|size|size.version()==global_save_adapter::planet_size::CURATED_PLANET_SIZE_PROFILE_VERSION);
        let fleet=if generation_v2{
            // Actual site access from the exact selected plan; keep the
            // historical SessionStart intact for owner/checkpoint matching.
            fleet::Fleet::new_unified_station_v2(fleet_profile.clone(),direction,heading,&view.terrain,&view.layout,plan)?
        }else{native_fleet::prepare_for_profile(fleet_profile,direction,heading)?};
        let (bridge,owner,fleet,guard)=prepared.finish_station(fleet,root,fleet_bank)?.into_quarantined();
        let identity=owner.world_identity();let tree_tag=owner.normal_tree_profile_tag().ok_or("actual station HD tree profile missing")?;
        let bytes=owner.normal_homebase_selection().ok_or("actual station original Homebase profile missing")?;
        if bridge.role()!=SessionRole::Solo||bridge.extended_world_identity()!=Some(identity)||bridge.station_solo_world()!=Some(identity)
            ||bridge.compact_extended_selected()!=compact_station||owner.compact_storage_enabled()!=compact_station
            ||owner.combined_station_industry_enabled()!=combined_industry||guard.combined_station_industry_enabled()!=combined_industry
            ||owner.robot_track_profile()!=expected_tracks.as_ref()||!native_robots::RobotModels::matches_support_profile(world,owner.robot_track_profile())
            ||owner.generator_terms()!=expected_generator||!generator_sources_ready(world,root,bridge.profile().identity(),owner.generator_terms())
            ||owner.storage_power_enabled()!=combined_industry||owner.industry().is_some()!=combined_industry
            ||!bridge.station_solo_pending()||!owner.station_activation_pending()||bank.profile_tag()!=Some(tree_tag)
            ||owner.station_fleet_model_tag()!=fleet_bank.profile_tag()||owner.station_fleet_model_terms()!=fleet_bank.frozen_bytes()
            ||bytes!=plan.frozen_selection_bytes().as_slice(){return Err("actual selected station owner readback differs".into());}
        let home=home.bind_selected(identity,bytes)?;
        let selected=owner.station_selection().ok_or("actual station selection missing")?.clone();
        let inspection=sources.bind_to_owner(root,selected,&owner.station_read(&bridge)?,bridge.surface().ok_or("actual station Frost missing")?,&view.terrain,&view.layout,world)?;
        let controls=GlobalSessionControls::attach(&start,&bridge)?;
        let mut play=NativeSessionPlay::from_pair(controls,bridge,root,&view.terrain,&view.layout,&story,true,Some(plan))?;
        play.normal_tree_tag=Some(tree_tag);
        Ok(PreparedNativeStation{play,owner,fleet,guard,inspection,home,tree_tag})
    }
}

pub(super) struct PreparedNativeStation{play:NativeSessionPlay,owner:ExtendedSessionOwner,fleet:fleet::Fleet,guard:StationActivationGuard,
    inspection:NativeStationInspection,home:native_homebase::SelectedNormalHomebase,tree_tag:u64}
impl PreparedNativeStation{
    /// Installs only the single real pending pair. The existing renderer
    /// stages this exact restored Frost and actual decoded player position,
    /// not a dummy first gameplay tick or the previous configured spawn.
    /// Caller clears its entire pending owner on any installation failure.
    pub(super) fn install(self,world:&mut World)->Result<StationActivationGuard,String>{
        let Self{mut play,owner,fleet,guard,inspection,home,tree_tag}=self;
        if world.contains_resource::<NativeSessionPlay>()||world.contains_resource::<ExtendedSessionOwner>()||world.contains_resource::<NativeStationInspection>(){
            return Err("competing actual native station owner".into());}
        if !native_robots::RobotModels::matches_support_profile(world,owner.robot_track_profile()){
            return Err("actual selected original robot track support changed before station install".into());}
        if !generator_sources_ready(world,&play.root,play.bridge.profile().identity(),owner.generator_terms()){
            return Err("actual selected original generator changed before station install".into());}
        let identity=owner.world_identity();
        let body=play.bridge.runtime().movement();let foot=body.foot_body();let dir=foot.try_normalize().ok_or("actual restored foot direction missing")?;
        let heading=body.heading();let pose=play.bridge.runtime().camera();let frame={let view=world.resource::<WorldView>();
            let radial=view.support.support_radius(&view.terrain,dir).map_or(foot,|r|dir*r);LocalFrame::from_radial(radial,dir)?};
        {let mut stream=world.resource_mut::<GlobalStreamRender>();stream.request_snow_pair_reset();stream.set_frame(frame);stream.set_observers(&[dir])?;
            play.refresh_resident_frost(&stream)?;}
        {let mut pilot=world.resource_mut::<Pilot>();pilot.dir=dir;pilot.heading=heading;pilot.pitch=pose.forward.dot(dir).clamp(-1.,1.).asin();
            pilot.frame=frame;pilot.distance=0.;pilot.captured=false;}
        let camera=Transform::from_translation(frame.body_to_local(pose.origin_body).as_vec3())
            .looking_to(frame.vector_to_local(pose.forward).as_vec3(),frame.vector_to_local(pose.up).as_vec3());
        {let mut query=world.query_filtered::<&mut Transform,With<GlobalCamera>>();*query.single_mut(world).map_err(|_|"actual single station camera missing")?=camera;}
        world.insert_resource(play);world.insert_resource(owner);world.insert_resource(inspection);
        native_homebase::install_selected(world,home)?;
        native_owner_trees::bind_verified_solo(world,identity,tree_tag)?;
        native_fleet::attach_prepared(world,fleet,identity)?;
        if guard.combined_station_industry_enabled(){native_industry_runtime::bind_combined_home(world)?;}
        Ok(guard)
    }
}

/// The selected live station support is rebuilt with the actual base and
/// village support mirror. Pending restore publishes ONLY already-paid
/// original wings; ordinary subsequent sync never buys or creates a stage.
pub(super) fn sync_support(world:&mut World,view:&mut WorldView,frame:LocalFrame)->Result<bool,String>{
    if !world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.station_solo_world().is_some()){return Ok(true);}
    if !world.contains_resource::<NativeStationInspection>()||!world.contains_resource::<ExtendedSessionOwner>(){return Err("selected station inspection/owner missing".into());}
    world.resource_scope(|world,play:Mut<NativeSessionPlay>|world.resource_scope(|world,owner:Mut<ExtendedSessionOwner>|
        world.resource_scope(|world,mut inspection:Mut<NativeStationInspection>|{
            let Some(plan)=native_homebase::ready_plan_with_owner(world,&play.bridge,&owner).cloned()else{return Ok(false);};
            if owner.station_activation_pending()!=play.bridge.station_solo_pending(){return Err("actual station quarantine disagreement".into());}
            let ready=if owner.station_activation_pending(){inspection.publish_restored_paid(world,view,&play,&owner,frame)?}
                else{inspection.resync_paid_support(world,view,&plan,&owner.station_read(&play.bridge)?,frame)?};
            let count=owner.station_read(&play.bridge)?.paid_stage().paid_wings().len();
            Ok(ready&&view.support.normal_vehicle_support_ready(&plan,count))
        })))
}

pub(super) fn clear(world:&mut World){if let Some(mut inspection)=world.remove_resource::<NativeStationInspection>(){inspection.clear_roots(world);}}

/// Non-forgeable combined actual native read. Constructed only from the
/// same live quarantined World and consumed immediately by the existing
/// core guard; no stand-in readiness boolean is provided by external UI.
pub(crate) struct NativeStationActivationRead{paid:NativeStationPaidReady,world:replica::WorldIdentity,source:u64,model_tag:u64,
    foot:NativeNormalFootStamp,parked:NativeStationParkedStamp}
impl NativeStationActivationRead{
    pub(crate) fn matches(&self,guard:&StationActivationGuard,owner:&ExtendedSessionOwner,bridge:&GlobalSessionBridge,
        fleet:&fleet::Fleet,root:&Path,bank:&VerifiedHdFleetModelBank)->bool{
        let movement=bridge.runtime().movement();
        self.world==guard.world()&&self.source==guard.source()&&self.model_tag==guard.model_tag()
            &&self.foot.world==self.world&&self.foot.source==self.source&&self.foot.foot==movement.foot_body()
            &&self.foot.height_m.to_bits()==bridge.runtime().settings().body(movement.crouched()).to_bits()
            &&self.parked.world==self.world&&self.parked.source==self.source&&self.parked.pose==fleet.wood_pose_key()&&self.parked.pose.is_none()
            &&self.paid.matches(guard,owner,bridge)&&bank.profile_tag()==Some(self.model_tag)
            &&owner.station_fleet_model_terms()==bank.frozen_bytes()&&guard.matches_current(owner,bridge,fleet,root,bank)
    }
}
pub(super) fn current_activation_read(world:&World,guard:&StationActivationGuard)->Result<Option<NativeStationActivationRead>,String>{
    let play=world.get_resource::<NativeSessionPlay>().ok_or("actual pending station session missing")?;
    let owner=world.get_resource::<ExtendedSessionOwner>().ok_or("actual pending station owner missing")?;
    let fleet=world.get_resource::<fleet::Fleet>().ok_or("actual pending station Fleet missing")?;
    let bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual pending station Fleet bank missing")?;
    if play.fatal_visual||!guard.matches_current(owner,&play.bridge,fleet,&play.root,bank){return Err("actual pending station authority changed".into());}
    if !native_robots::RobotModels::matches_support_profile(world,owner.robot_track_profile()){return Err("actual pending original robot tracks import/profile changed".into());}
    if !generator_sources_ready(world,&play.root,play.bridge.profile().identity(),owner.generator_terms()){return Err("actual pending original generator import/profile changed".into());}
    if !native_fleet::originals_ready(world,&play.root)?{return Ok(None);}
    let pilot=world.resource::<Pilot>();let stream=world.resource::<GlobalStreamRender>();let view=world.resource::<WorldView>();
    let Some(plan)=native_homebase::ready_plan(world,&play.bridge)else{return Ok(None);};
    if !view.support.normal_vehicle_support_ready(plan,guard.stage().paid_wings().len())||!normal_foot_is_current(play,pilot,stream,
        world.get_resource::<GlobalDecorBridge>(),world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>())
        ||!play.history_ready||!play.snow_ready||!stream.observers_ready()||view.center.is_none()||play.object_scene_frame!=Some(pilot.frame)
        ||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=play.object_stamp||play.object_stamp.is_none(){return Ok(None);}
    let Some(foot)=play.normal_foot_ready else{return Ok(None);};let Some(parked)=play.normal_station_parked else{return Ok(None);};
    let gate=world.get_resource::<native_fleet::NativeFleetFrame>().ok_or("actual station Fleet gate missing")?;
    if !gate.station_attachment_current(play,fleet,bank)||parked.pose!=fleet.wood_pose_key()||parked.pose.is_some(){return Err("actual starting station Fleet/body proof differs".into());}
    let inspection=world.get_resource::<NativeStationInspection>().ok_or("actual station paid scene missing")?;
    let Some(paid)=inspection.paid_scene_activation_read(guard,world,view,play,owner)else{return Ok(None);};
    // The true combined detached and current live candidate is checked again
    // below by the core proof. While any real restored presentation is still
    // loading, do not consume the guard or move the canonical world clock.
    if guard.combined_station_industry_enabled()&&!native_station::combined_live_ready(world,view,play,owner){return Ok(None);}
    let read=NativeStationActivationRead{paid,world:guard.world(),source:guard.source(),model_tag:guard.model_tag(),foot,parked};
    if !read.matches(guard,owner,&play.bridge,fleet,&play.root,bank){return Err("actual station stationary release proof differs".into());}
    Ok(Some(read))
}
pub(super) fn release(world:&mut World,guard:StationActivationGuard,read:NativeStationActivationRead)->Result<(),String>{
    // No intervening system, transform update, simulation or owner mutation
    // between this actual immutable read and consuming the single guard.
    let proof={let owner=world.resource::<ExtendedSessionOwner>();let play=world.resource::<NativeSessionPlay>();
        let fleet=world.resource::<fleet::Fleet>();let bank=world.resource::<VerifiedHdFleetModelBank>();
        if guard.combined_station_industry_enabled(){
            let inspection=world.resource::<NativeStationInspection>();let view=world.resource::<WorldView>();
            let witness=CombinedLiveStationCheckpointWitness::new(inspection,world,view,play,owner)?;
            StationActivationProof::from_actual_native_combined_read(&guard,&read,owner,&play.bridge,fleet,&play.root,bank,&witness)?
        }else{StationActivationProof::from_actual_native_read(&guard,&read,owner,&play.bridge,fleet,&play.root,bank)?}};
    world.resource_scope(|world,mut owner:Mut<ExtendedSessionOwner>|world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|{
        let root=play.root.clone();owner.release_station_activation(&mut play.bridge,world.resource::<fleet::Fleet>(),&root,world.resource::<VerifiedHdFleetModelBank>(),guard,proof)
    }))
}
