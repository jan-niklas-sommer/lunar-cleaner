//! Native-only ownership adjunct for the actual E249 GlobalSessionBridge.
//! Optional domains and admission/payment proofs only: NO second FrostSurface,
//! ForestEconomy, Story, transport, world clock or live Garage.
use crate::{
    fleet::{Fleet, Garage, GarageSpend, GarageSpendKind},
    fleet_profiles::{FleetProfiles,FleetResearchFactors,ValidatedGarageLedger},
    global_automation::{JobId,Robot,RobotId,RobotKind,RobotPowerTerms,RobotQuote,WorkIntent,WorkPermit},
    global_checkpoint::{CheckpointContext,CheckpointExpectation},
    global_extended_checkpoint::{self,ExtendedCapture,ExtendedCheckpoint,ExtendedLoaded,ExtendedProfiles,
        CompactExtendedCheckpointRead,CompactExtendedLoaded,PagedExtendedMode,COMPACT_EXTENDED_FROST_LIMITS,
        MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES,
        CombinedStationIndustryRead,ExtendedSceneWitness,FrozenIndustryEnvironment,FrozenNormalSceneTerms,GarageDebitKey,LocalExternalAdmission,SharedExternalLedger,
        robot_contact_plane::{FrozenRobotTrackProfile,VerifiedRobotTrackSource},
        station::{FrozenStationSelection,PreparedStationPublication,StationAuthorityRead,StationPurchaseIntent,StationPurchaseReceipt,StationStage}},
    global_vegetation_icicles::owner_tree_bank::{VerifiedOwnerTreeBank,hd_fleet_model_bank::VerifiedHdFleetModelBank},
    preview_world_support::NormalHomebasePlan,
    global_industry_state::{IndustryAuthority,IndustryDebitQuote,IndustryFrame,IndustryItem,IndustrySettings,
        IndustryState,IndustryView,IndustryViewTerms,IndustryStructuralRead,PaidIndustryOrder},
    global_progress_stats::{FrameClock,GlobalProgressStats,ObserveResult,ProgressAuthority,ProgressReport,
        ReceiptAttribution,ReceiptRef,Scope,StatsActor},
    global_research::{self,AuthorityMode,DebitResult,FrozenResearchProfile,GlobalResearch,PaidRank,
        RankDebitQuote,ResearchAuthority,ResearchEffects,ResearchNode,ResearchQuote,ResearchReceipt,ResearchTrack},
    global_session_bridge::{ConsumedLocalGroundOffer,ExternalGroundCause,ExternalGroundRead,GlobalSessionBridge,
        ExtendedReplicaCapture,HdCombinedActivationWitness,HdNetworkActivationWitness,SessionRole,SessionStart,SessionTick},
    global_session_controls::GlobalSessionControls,
    global_supply::{self,BuildKind,BuildLinks,BuildQuote,Building,BuildingId,ConsumerId,GasFieldId,ServiceNeed,ServiceRequest,
        ConsumedServiceGrant,InstalledServiceGrant,gas_generator::FrozenGasGeneratorTerms},
    global_world_time::{ConfirmedWorldFrame,WorldTimeSnapshot},global_object_frost::ObjectPresentationStamp,
    global_movement::jetpack::{FrozenJetpackProfile,ConfirmedJetpackReserve,JetpackReserveRecord,JetpackStep},
    layout::ForestLayout,preview_coop::{JoinTicket,TransportScope},preview_economy::{ForestEconomy,ResearchHeatFactors},
    replica::WorldIdentity,save::ForestWorldIdentity,thaw::{FrostCell,FrostSurface,FrostTileSnapshot,FrostTileState,ThawDelta},
};
use bevy::{math::DVec3,prelude::Resource};
use std::{collections::BTreeMap,fs,net::SocketAddrV4,path::{Path,PathBuf},sync::Arc};

/// Explicit new-game capabilities, no fallback on archived/legacy saves.
#[derive(Clone,Copy,Debug)]
pub(crate) struct ExtendedSelection {
    pub industry:bool,pub research:Option<ResearchProfileSource>,pub fleet:bool,
    pub progress_stats:bool,pub world_time:bool,pub configured_heat:bool,
}
#[derive(Clone,Copy,Debug)]
pub(crate) enum ResearchProfileSource { Balancing, Standard, PlaytestKompakt }
fn load_profiles(start:&SessionStart<'_>,select:ExtendedSelection)->Result<ExtendedProfiles,String>{
    load_profiles_with_storage(start,select,false)
}
fn load_profiles_with_storage(start:&SessionStart<'_>,select:ExtendedSelection,storage_power:bool)->Result<ExtendedProfiles,String>{
    let root=start.asset_root;
    if storage_power&&(!select.world_time||!select.industry||!select.fleet){
        return Err("actual storage power needs timed Solo industry and fleet".into());
    }
    if !(select.world_time||select.research.is_some())
        ||(select.industry||select.fleet||select.progress_stats||select.configured_heat)&&!select.world_time {
        return Err("explicit extended selection needs its actual timed capabilities".into());
    }
    // A native caller selecting stats must wire note_direct_receipts and
    // the exact external receipt/end-of-frame hooks below, not a local rate.
    let path=root.join("balancing.toml");
    let balance=fs::read_to_string(&path).map_err(|e|format!("{}: {e}",path.display()))?;
    let mut industry=select.industry.then(||IndustrySettings::from_toml(&balance)).transpose()?;
    let research=select.research.map(|which|match which {
        ResearchProfileSource::Balancing=>FrozenResearchProfile::from_toml(&balance),
        ResearchProfileSource::Standard|ResearchProfileSource::PlaytestKompakt=>{
            let (file,id)=match which {
                ResearchProfileSource::Standard=>("standard.toml","standard"),
                ResearchProfileSource::PlaytestKompakt=>("playtest_kompakt.toml","playtest_kompakt"),_=>unreachable!(),
            };
            let path=root.join("campaign-profiles").join(file);
            let source=fs::read_to_string(&path).map_err(|e|format!("{}: {e}",path.display()))?;
            let profile=FrozenResearchProfile::from_toml(&source)?;
            if profile.id()!=id {return Err("selected frozen research profile ID mismatch".into());}
            Ok(profile)
        }
    }).transpose()?;
    let industry_environment=select.industry.then(||{
        let selected_day=match select.research {
            Some(ResearchProfileSource::Standard)=>Some("standard.toml"),
            Some(ResearchProfileSource::PlaytestKompakt)=>Some("playtest_kompakt.toml"),
            _=>None,
        };
        let day=selected_day.map(|name|{
            let p=root.join("campaign-profiles").join(name);
            fs::read_to_string(&p).map_err(|e|format!("{}: {e}",p.display()))
        }).transpose()?;
        FrozenIndustryEnvironment::from_toml(&balance,day.as_deref().unwrap_or(&balance))
    }).transpose()?;
    let fleet=select.fleet.then(||FleetProfiles::from_toml(&balance)?.for_global_field(start.profile.face_resolution())).transpose()?;
    // E288: the selected current source root carries both the energy-free
    // Fleet and robot-only allocation on the existing storage distribution.
    // Absent historical capability retains its previous frozen identity.
    if storage_power&&fleet.as_ref().is_some_and(FleetProfiles::energy_free_players){
        let terms=RobotPowerTerms::from_toml(&balance)?;
        industry=Some(industry.take().ok_or("robot power needs actual industry")?.with_robot_power_terms(terms)?);
    }
    Ok(ExtendedProfiles{industry,industry_environment,research,fleet,progress_stats:select.progress_stats,world_time:select.world_time,
        configured_heat:select.configured_heat,storage_power,normal_scene:None,station:None,jetpack:None,network_industry_topology_v15:false,network_hd_scene:None,local_split:false,paged_ground:false})
}
/// Trusted explicit selected compact matching-build Host/Guest topology
/// factory; legacy/ordinary compact profiles remain false. Actual frozen
/// industry catalog and canonical time are prerequisites, not defaults.
fn load_network_topology_profiles(start:&SessionStart<'_>,select:ExtendedSelection)->Result<ExtendedProfiles,String>{
    if !select.industry||!select.world_time{return Err("V15 requires actual selected timed network industry".into());}
    let mut profiles=load_profiles(start,select)?;
    if profiles.industry.is_none()||profiles.industry_environment.is_none(){return Err("V15 needs actual independently frozen industry/environment terms".into());}
    profiles.network_industry_topology_v15=true;Ok(profiles)
}
/// Explicit original HD network on-foot profile. Both roles independently
/// verify the real normal plot, bank root and source commits. No local-only
/// Station/Fleet, paid industry topology, storage or Jetpack is selected.
fn load_hd_network_profiles(start:&SessionStart<'_>,selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank)
    ->Result<ExtendedProfiles,String>{
    if start.sandbox||selection.industry||selection.fleet||!selection.world_time||!selection.progress_stats
        ||selection.research.is_none()||!selection.configured_heat{
        return Err("original HD network scene requires timed on-foot configured tools/research/stats only".into());
    }
    let mut profiles=load_profiles(start,selection)?;
    profiles.network_hd_scene=Some(FrozenNormalSceneTerms::verified(start.terrain,start.layout,start.spawn.direction,start.asset_root,plan,bank)?);
    Ok(profiles)
}
fn load_normal_profiles(start:&SessionStart<'_>,selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank)
    ->Result<ExtendedProfiles,String>{
    if start.sandbox||selection.industry||selection.fleet||!selection.world_time||!selection.progress_stats||selection.research.is_none(){
        return Err("explicit normal original Homebase+HD requires timed Solo tools/research/stats only".into());
    }
    let mut profiles=load_profiles(start,selection)?;
    profiles.normal_scene=Some(FrozenNormalSceneTerms::verified(start.terrain,start.layout,start.spawn.direction,start.asset_root,plan,bank)?);
    Ok(profiles)
}
/// New explicit normal station profile; existing selected tools-only
/// Normal is not broadened. Engineering1 must have its actual local Fleet
/// capacity/drive consumer, no free rank or invented station price.
fn load_station_profiles(start:&SessionStart<'_>,selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,
    fleet_bank:&VerifiedHdFleetModelBank)->Result<ExtendedProfiles,String>{
    load_station_profiles_mode(start,selection,plan,bank,fleet_bank,false)
}
/// Only the separately selected combined capability opts into industry AND
/// the exact existing electrical storage/Fleet service. The old V5 station
/// constructor cannot reinterpret an industry request as this new profile.
fn load_station_profiles_mode(start:&SessionStart<'_>,selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,
    fleet_bank:&VerifiedHdFleetModelBank,combined_industry:bool)->Result<ExtendedProfiles,String>{
    if start.sandbox||selection.industry!=combined_industry||!selection.fleet||!selection.world_time||!selection.progress_stats||selection.research.is_none(){
        return Err("explicit normal station requires timed Solo research/tools and actual Fleet; industry/storage must match the selected combined capability".into());
    }
    let mut profiles=load_profiles_with_storage(start,selection,combined_industry)?;
    profiles.normal_scene=Some(FrozenNormalSceneTerms::verified(start.terrain,start.layout,start.spawn.direction,start.asset_root,plan,bank)?);
    let campaign=match selection.research.ok_or("actual station research profile missing")?{
        ResearchProfileSource::Balancing=>start.asset_root.join("balancing.toml"),
        ResearchProfileSource::Standard=>start.asset_root.join("campaign-profiles/standard.toml"),
        ResearchProfileSource::PlaytestKompakt=>start.asset_root.join("campaign-profiles/playtest_kompakt.toml"),
    };
    let source=fs::read_to_string(&campaign).map_err(|e|format!("{}: {e}",campaign.display()))?;
    let station=FrozenStationSelection::for_plan(plan,&source,start.asset_root,fleet_bank)?;
    let research=profiles.research.as_ref().ok_or("actual station research profile missing")?;
    if !station.matches_frozen_research(&research.frozen_identity_bytes()?)||station.profile_id()!=research.id(){
        return Err("station campaign prices do not match actual selected frozen research".into());
    }
    profiles.station=Some(station);Ok(profiles)
}
/// Actual selected immutable profile before loading any station save or
/// wallet. This is not a second owner. Native can preload its exact
/// original side/source witness once, then consume this same profile into
/// the one actual detached fresh/restore authority.
pub(crate) struct PreparedStationProfile{profiles:ExtendedProfiles,forest:ForestWorldIdentity,root:PathBuf,plan:NormalHomebasePlan}
impl PreparedStationProfile{
    /// Explicit separately selected durable E289 Solo profile. Only the
    /// already frozen original combined generator/robot scene may opt in.
    /// No earlier compact save or role is implicitly reinterpreted.
    pub(crate) fn with_paged_ground_selected(mut self,start:&SessionStart<'_>)->Result<Self,String>{
        if self.profiles.paged_ground||start.sandbox||!start.profile.requires_compact_frost()||start.profile.selected_size().is_none()
            ||start.profile.identity()!=&self.forest||start.asset_root.canonicalize().map_err(|e|e.to_string())?!=self.root
            ||self.profiles.generator_terms().is_none()||!self.robot_power_enabled()||self.profiles.network_hd_scene.is_some(){
            return Err("paged Solo requires actual selected generator/robot compact profile".into());
        }
        self.profiles.paged_ground=true;Ok(self)
    }
    /// Explicit local Solo V7 over this exact already prepared normal
    /// original Station/combined profile. Existing constructors opt out.
    pub(crate) fn with_jetpack_selected(mut self,start:&SessionStart<'_>)->Result<Self,String>{
        if start.sandbox||start.asset_root.canonicalize().map_err(|e|e.to_string())?!=self.root||start.profile.identity()!=&self.forest{
            return Err("foreign prepared original Station Jetpack selection".into());
        }
        select_jetpack_profile(start,&mut self.profiles)?;Ok(self)
    }
    /// New explicit compact V7 Solo identity, only over this actual already
    /// prepared combined Station/Industry/Storage/Fleet/Jetpack profile.
    /// A native caller must separately select its NEW private compact slot
    /// and install the same actual verified imported source before release.
    pub(crate) fn with_robot_tracks_selected(mut self,start:&SessionStart<'_>,source:&VerifiedRobotTrackSource)->Result<Self,String>{
        if start.sandbox||start.asset_root.canonicalize().map_err(|e|e.to_string())?!=self.root||start.profile.identity()!=&self.forest
            ||!self.combined_station_industry_enabled()||self.profiles.jetpack.is_none()||!self.profiles.configured_heat{
            return Err("original robot tracks require explicit actual combined Station/Industry/Storage/Jetpack with configured tools".into());
        }
        let scene=self.profiles.normal_scene.take().ok_or("actual original normal scene missing")?;
        self.profiles.normal_scene=Some(scene.with_robot_tracks(start.asset_root,source)?);Ok(self)
    }
    /// A separately selected original generator over the exact existing
    /// compact V7 Solo normal Station/Industry/Storage/Jetpack/Tracks owner.
    /// Merely having the asset, a legacy save or a V17 network profile never
    /// enables this capability. Actual native import/publication is separate.
    pub(crate) fn with_generator_selected(mut self,start:&SessionStart<'_>)->Result<Self,String>{
        if start.sandbox||start.asset_root.canonicalize().map_err(|e|e.to_string())?!=self.root||start.profile.identity()!=&self.forest
            ||!self.combined_station_industry_enabled()||self.profiles.jetpack.is_none()||!self.profiles.configured_heat
            ||self.robot_track_profile().is_none()||self.profiles.generator_terms().is_some()
            ||self.profiles.network_industry_topology_v15||self.profiles.network_hd_scene.is_some(){
            return Err("generator requires explicit actual compact normal Station/Industry/Storage/Jetpack/Tracks Solo profile".into());
        }
        let terms=global_extended_checkpoint::load_verified_generator_terms(start.asset_root)?;
        let industry=self.profiles.industry.take().ok_or("actual selected generator industry missing")?.with_generator_terms(terms)?;
        self.profiles.industry=Some(industry);Ok(self)
    }
    /// New combined generator-inclusive network preparation requires the
    /// exact independently selected original generator and E288 allocation.
    /// The actual role/profile factory below converts the complete prepared
    /// original scene to its distinct V19 Host/Guest role.
    pub(crate) fn with_combined_generator_selected(self,start:&SessionStart<'_>,expected:FrozenGasGeneratorTerms)->Result<Self,String>{
        if !self.robot_power_enabled()||!self.fleet_profile().energy_free_players()
            ||global_extended_checkpoint::load_verified_generator_terms(start.asset_root)?.frozen_identity_bytes()?!=expected.frozen_identity_bytes()?{
            return Err("combined V19 requires actual matching generator root and robot-only power terms".into());
        }
        let selected=self.with_generator_selected(start)?;
        if selected.generator_terms()!=Some(expected){return Err("actual combined V19 generator source changed".into());}
        Ok(selected)
    }
    pub(crate) fn robot_track_profile(&self)->Option<&FrozenRobotTrackProfile>{self.profiles.robot_track_profile()}
    pub(crate) fn generator_terms(&self)->Option<FrozenGasGeneratorTerms>{self.profiles.generator_terms()}
    pub(crate) fn station_selection(&self)->&FrozenStationSelection{self.profiles.station.as_ref().expect("actual prepared station selection")}
    pub(crate) fn fleet_profile(&self)->&FleetProfiles{self.profiles.fleet.as_ref().expect("actual prepared station Fleet")}
    pub(crate) fn combined_station_industry_enabled(&self)->bool{self.profiles.industry.is_some()&&self.profiles.storage_power}
    pub(crate) fn robot_power_enabled(&self)->bool{self.profiles.industry.as_ref().is_some_and(IndustrySettings::robot_power_enabled)}
    fn validate_context(&self,start:&SessionStart<'_>,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank)->Result<(),String>{
        let root=start.asset_root.canonicalize().map_err(|e|e.to_string())?;
        let mut actual=FrozenNormalSceneTerms::verified(start.terrain,start.layout,start.spawn.direction,start.asset_root,&self.plan,bank)?;
        if self.robot_track_profile().is_some(){
            // Actual immutable original source/terms rechecked for this
            // precise root before minting fresh or detached resume identity.
            let current=VerifiedRobotTrackSource::verify(start.asset_root)?;
            actual=actual.with_robot_tracks(start.asset_root,&current)?;
        }
        if start.sandbox||root!=self.root||start.profile.identity()!=&self.forest
            ||self.profiles.normal_scene.as_ref()!=Some(&actual)||!self.station_selection().matches_plan(&self.plan)
            ||!self.station_selection().matches_verified_fleet_bank(start.asset_root,fleet_bank){
            return Err("foreign or changed actual prepared original station/HD Fleet context".into());
        }
        if let Some(selected)=self.profiles.jetpack{
            if FrozenJetpackProfile::load(start.asset_root,&start.spawn.movement_settings)?!=selected{
                return Err("changed actual prepared original Jetpack terms".into());
            }
        }
        if self.robot_power_enabled(){
            // Revalidate the exact root terms before constructing fresh or
            // restoring a checkpoint; never enable a new mode by save data.
            let balance=fs::read_to_string(root.join("balancing.toml")).map_err(|e|e.to_string())?;
            let terms=RobotPowerTerms::from_toml(&balance)?;
            let current=FleetProfiles::from_toml(&balance)?.for_global_field(start.profile.face_resolution())?;
            let mut industry=IndustrySettings::from_toml(&balance)?.with_robot_power_terms(terms)?;
            if let Some(generator)=self.generator_terms(){industry=industry.with_generator_terms(generator)?;}
            if !current.energy_free_players()
                ||postcard::to_stdvec(&current).map_err(|e|e.to_string())?!=postcard::to_stdvec(self.fleet_profile()).map_err(|e|e.to_string())?
                ||industry.frozen_identity_bytes()?!=self.profiles.industry.as_ref().ok_or("selected robot power industry missing")?.frozen_identity_bytes()?{
                return Err("changed selected E288 source terms".into());
            }
        }
        if let Some(selected)=self.generator_terms(){
            if global_extended_checkpoint::load_verified_generator_terms(start.asset_root)?.frozen_identity_bytes()?!=selected.frozen_identity_bytes()?{
                return Err("changed actual prepared generator source/terms".into());
            }
        }Ok(())
    }
}
/// Independently freeze the actual full original source bank before either
/// Host creates the detached authority or a read-only Guest validates a
/// ticket. No old profile inference and no native readiness granted here.
fn load_hd_combined_network_profiles(start:&SessionStart<'_>,selection:ExtendedSelection,plan:&NormalHomebasePlan,
    bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,tracks:&VerifiedRobotTrackSource)->Result<ExtendedProfiles,String>{
    let prepared=ExtendedSessionOwner::prepare_combined_station_profile(start,selection,plan,bank,fleet_bank)?
        .with_jetpack_selected(start)?.with_robot_tracks_selected(start,tracks)?;
    prepared.validate_context(start,bank,fleet_bank)?;
    let mut profiles=prepared.profiles;
    profiles.network_hd_scene=profiles.normal_scene.take();
    profiles.network_industry_topology_v15=true;
    if !profiles.hd_combined_network_selected(){return Err("incomplete actual combined HD network source selection".into());}
    Ok(profiles)
}
/// Explicit separately selected V19 generator-network domain; old V17
/// factory never loads or considers the generator even when its asset exists.
fn load_hd_combined_generator_network_profiles(start:&SessionStart<'_>,selection:ExtendedSelection,plan:&NormalHomebasePlan,
    bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,tracks:&VerifiedRobotTrackSource,
    expected:FrozenGasGeneratorTerms)->Result<ExtendedProfiles,String>{
    if !start.profile.requires_compact_frost()||start.profile.selected_size().is_none(){
        return Err("combined V19 requires explicit selected compact planet geometry".into());
    }
    let prepared=ExtendedSessionOwner::prepare_combined_station_profile(start,selection,plan,bank,fleet_bank)?
        .with_jetpack_selected(start)?.with_robot_tracks_selected(start,tracks)?.with_combined_generator_selected(start,expected)?;
    prepared.validate_context(start,bank,fleet_bank)?;
    let mut profiles=prepared.profiles;
    profiles.network_hd_scene=profiles.normal_scene.take();
    profiles.network_industry_topology_v15=true;
    if !profiles.hd_combined_generator_network_selected(){return Err("incomplete actual combined V19 original generator source".into());}
    Ok(profiles)
}
fn select_jetpack_profile(start:&SessionStart<'_>,profiles:&mut ExtendedProfiles)->Result<(),String>{
    if start.sandbox||!profiles.world_time||profiles.jetpack.is_some(){return Err("invalid explicit timed local Solo Jetpack selection".into());}
    profiles.jetpack=Some(FrozenJetpackProfile::load(start.asset_root,&start.spawn.movement_settings)?);Ok(())
}
fn context<'a>(start:&SessionStart<'a>)->CheckpointContext<'a> {
    CheckpointContext{profile:start.profile,layout:start.layout,story_settings:start.story_settings,
        asset_root:start.asset_root,sandbox:start.sandbox}
}
fn matches_hd_combined_terms(profiles:&ExtendedProfiles,bridge:&GlobalSessionBridge)->Result<bool,String>{
    if !profiles.hd_combined_network_selected(){return Ok(bridge.hd_combined_network_terms().is_none()&&bridge.hd_combined_generator_network_terms().is_none());}
    let Some((scene,station,jetpack))=bridge.hd_combined_network_terms()else{return Ok(false);};
    let hd=profiles.network_hd_scene.as_ref().ok_or("actual combined HD original scene missing")?;
    let selection=profiles.station.as_ref().ok_or("actual combined HD original station missing")?;
    let pack=profiles.jetpack.ok_or("actual combined HD original Jetpack missing")?;
    let generator=profiles.generator_terms().filter(|_|profiles.hd_combined_generator_network_selected())
        .map(FrozenGasGeneratorTerms::frozen_identity_bytes).transpose()?;
    Ok(scene==hd.frozen_bytes()?.as_slice()&&station==selection.frozen_bytes()&&jetpack==pack.frozen_bytes().as_slice()
        &&bridge.hd_combined_generator_network_terms()==generator.as_deref()&&bridge.local_split_selected()==profiles.local_split
        &&bridge.paged_ground_selected()==profiles.paged_ground
        &&bridge.hd_network_scene_selection().is_some_and(|(_,plan,tag)|(plan,tag)==(hd.homebase_selection(),hd.tree_profile_tag())))
}
fn role(bridge:&GlobalSessionBridge)->Result<AuthorityMode,String> {
    match bridge.role(){SessionRole::Solo=>Ok(AuthorityMode::NormalSolo),SessionRole::Host=>Ok(AuthorityMode::NormalHost),
        SessionRole::Guest=>Err("read-only guest has no extended owner".into())}
}

/// Do not expose a fresh/restored pair until the ACTUAL native Fleet has
/// accepted its matching garage. Failed installation drops the new bridge;
/// restoring the real wallet never replays a purchase or vehicle charge.
pub(crate) struct PreparedExtendedSession {
    bridge:GlobalSessionBridge,owner:ExtendedSessionOwner,saved_garage:Option<ValidatedGarageLedger>,
}
impl PreparedExtendedSession {
    pub(crate) fn fleet_profile(&self)->Option<&FleetProfiles>{self.owner.fleet_profile()}
    pub(crate) fn normal_homebase_selection(&self)->Option<&[u8]>{self.owner.normal_homebase_selection()}
    pub(crate) fn normal_tree_profile_tag(&self)->Option<u64>{self.owner.normal_tree_profile_tag()}
    pub(crate) fn hd_network_scene_selection(&self)->Option<(&[u8],u64)>{self.owner.hd_network_scene_selection()}
    pub(crate) fn station_selection(&self)->Option<&FrozenStationSelection>{self.owner.station_selection()}
    pub(crate) fn station_fleet_model_tag(&self)->Option<u64>{self.owner.station_fleet_model_tag()}
    pub(crate) fn station_fleet_model_terms(&self)->Option<&[u8]>{self.owner.station_fleet_model_terms()}
    pub(crate) fn combined_station_industry_enabled(&self)->bool{self.owner.combined_station_industry_enabled()}
    pub(crate) fn station_stage(&self)->Result<Option<StationStage>,String>{
        if self.station_selection().is_none(){return Ok(None);}
        Ok(Some(self.owner.station_read(&self.bridge)?.paid_stage()))
    }
    pub(crate) fn finish(self,fleet:Option<&mut Fleet>)->Result<(GlobalSessionBridge,ExtendedSessionOwner),String> {
        // A selected paid station/Fleet+HD scene must finish only with its
        // real prepared native support/publication transaction. The old
        // Fleet-only finish cannot publish restored paid geometry or even
        // unlock the as-yet unproven combined HD vehicle path.
        if self.station_selection().is_some(){return Err("selected original station requires actual prepared Fleet+HD scene publication".into());}
        if self.hd_network_scene_selection().is_some(){return Err("selected original HD network requires separate quarantined native scene publication".into());}
        let Self{bridge,owner,saved_garage}=self;
        install_prepared_garage(&owner,fleet,saved_garage.as_ref())?;
        Ok((bridge,owner))
    }
    /// Expose the one selected original HD Host pair solely for native
    /// preparation. No arbitrary readiness release is available here.
    pub(crate) fn finish_hd_network_quarantined(self)->Result<(GlobalSessionBridge,ExtendedSessionOwner),String>{
        let Self{bridge,owner,saved_garage}=self;
        owner.check_bridge_binding(&bridge)?;
        if owner.hd_network_scene_selection().is_none()||!bridge.hd_network_quarantined()
            ||bridge.role()!=SessionRole::Host||saved_garage.is_some()||owner.fleet_profile().is_some()
            ||owner.station_selection().is_some()||owner.industry.is_some(){
            return Err("foreign original HD network quarantined owner".into());
        }
        Ok((bridge,owner))
    }
    /// Same actual detached original selected Host pair and the sole real
    /// Fleet. Install its typed Garage once, keep both native/bridge gates
    /// quarantined; old V16 or StationSolo activation cannot release this.
    pub(crate) fn finish_hd_combined_quarantined(self,mut fleet:Fleet,root:&Path,bank:&VerifiedHdFleetModelBank)
        ->Result<PreparedHdCombinedActivation,String>{
        let Self{bridge,owner,saved_garage}=self;
        owner.check_bridge_binding(&bridge)?;
        if !owner.profiles.hd_combined_network_selected()||!owner.station_activation_pending||!bridge.hd_network_quarantined()
            ||bridge.role()!=SessionRole::Host||!owner.station_selection().is_some_and(|s|s.matches_verified_fleet_bank(root,bank))
            ||fleet.hd_wood_world().is_some()||fleet.selected_profile().is_some()||fleet.seated()||fleet.garage_open(){
            return Err("foreign or already active combined original HD network Fleet".into());
        }
        install_prepared_garage(&owner,Some(&mut fleet),saved_garage.as_ref())?;
        fleet.bind_hd_wood_world(owner.world)?;
        Ok(PreparedHdCombinedActivation{bridge,owner,fleet})
    }
    /// Real explicit station finish first creates only a QUARANTINED
    /// canonical pair and actual owned dormant Fleet. All Garage ownership,
    /// battery and Engineering terms are restored exactly once on this
    /// detached Fleet; no purchases/charges replay. The normal finish
    /// cannot return station. Actual native current roots, HD collision and
    /// original model readiness must still release the single pair.
    pub(crate) fn finish_station(self,mut fleet:Fleet,asset_root:&Path,bank:&VerifiedHdFleetModelBank)->Result<PreparedStationActivation,String>{
        let Self{mut bridge,owner,saved_garage}=self;
        owner.check_bridge_binding(&bridge)?;
        if owner.profiles.hd_combined_network_selected()||!owner.station_activation_pending||!owner.station_selection().is_some_and(|s|s.matches_verified_fleet_bank(asset_root,bank)){
            return Err("actual selected station HD Fleet bank/quarantine unavailable".into());
        }
        if fleet.hd_wood_world().is_some()||fleet.selected_profile().is_some()||fleet.seated()||fleet.garage_open(){
            return Err("actual prepared station Fleet must be dormant and unbound".into());
        }
        install_prepared_garage(&owner,Some(&mut fleet),saved_garage.as_ref())?;
        fleet.bind_hd_wood_world(owner.world)?;
        // Actual bridge also quarantines its direct/seat ticks before the
        // native controls attach; owner-only gating would not protect a
        // prematurely dispatched direct bridge heat/movement frame.
        bridge.prepare_station_solo_seat(owner.world)?;
        let guard=StationActivationGuard::new(&owner,&bridge,&fleet,asset_root,bank)?;
        Ok(PreparedStationActivation{bridge,owner,fleet,guard})
    }
}
fn install_prepared_garage(owner:&ExtendedSessionOwner,fleet:Option<&mut Fleet>,saved:Option<&ValidatedGarageLedger>)->Result<(),String>{
    match (owner.fleet_profile(),fleet,saved){
        (None,None,None)=>{},
        (Some(profile),Some(fleet),saved)=>{
            let initial=fleet.garage_ledger()?;
            if !initial.matches_profile(profile)||initial.owned().iter().any(|&v|v)
                ||initial.battery_kwh().iter().any(|&v|v!=0.0)
                ||initial.purchase_spent()!=0.0||initial.charge_spent()!=0.0{
                return Err("schema-3 owner requires actual pristine matching normal fleet".into());
            }
            let machine=global_extended_checkpoint::paid_fleet_factors_for_profiles(&owner.profiles,owner.research.as_ref())?;
            fleet.install_research_machine(machine)?;
            if let Some(proof)=saved{fleet.restore_unified_garage(proof)?;}
        }
        _=>return Err("actual native fleet/capability mismatch".into()),
    }Ok(())
}
/// Exactly one detached combined HD Host authority/garage, awaiting actual
/// combined native proof. No public activation or old profile fallback.
pub(crate) struct PreparedHdCombinedActivation{bridge:GlobalSessionBridge,owner:ExtendedSessionOwner,fleet:Fleet}
impl PreparedHdCombinedActivation{
    pub(crate) fn bridge(&self)->&GlobalSessionBridge{&self.bridge}
    pub(crate) fn owner(&self)->&ExtendedSessionOwner{&self.owner}
    pub(crate) fn fleet(&self)->&Fleet{&self.fleet}
    pub(crate) fn into_quarantined(self)->(GlobalSessionBridge,ExtendedSessionOwner,Fleet){(self.bridge,self.owner,self.fleet)}
}
/// Guest retains only independently verified immutable matching terms.
/// No writable Garage/IndustryState/Frost or reusable owner is returned.
pub(crate) struct HdCombinedGuestTerms{world:WorldIdentity,profiles:ExtendedProfiles}
impl HdCombinedGuestTerms{
    pub(crate) fn world(&self)->WorldIdentity{self.world}
    pub(crate) fn fleet_profile(&self)->&FleetProfiles{self.profiles.fleet.as_ref().expect("validated combined Fleet")}
    pub(crate) fn station_selection(&self)->&FrozenStationSelection{self.profiles.station.as_ref().expect("validated combined station")}
    pub(crate) fn robot_track_profile(&self)->&FrozenRobotTrackProfile{self.profiles.robot_track_profile().expect("validated combined track source")}
    pub(crate) fn jetpack_profile(&self)->&FrozenJetpackProfile{self.profiles.jetpack.as_ref().expect("validated combined Jetpack")}
    pub(crate) fn industry_settings(&self)->&IndustrySettings{self.profiles.industry.as_ref().expect("validated combined industry")}
    pub(crate) fn product_profile_switches(&self)->(bool,bool,bool,bool){(self.profiles.research.is_some(),self.profiles.progress_stats,self.profiles.world_time,self.profiles.storage_power)}
    pub(crate) fn generator_terms(&self)->Option<FrozenGasGeneratorTerms>{self.profiles.generator_terms()}
}
/// Own the single actual prepared bridge/owner/Fleet until native takes
/// them together into its non-live quarantine (not a temporary sidecar
/// wallet/scene). Borrowed accessors are read-only for actual staging.
pub(crate) struct PreparedStationActivation{bridge:GlobalSessionBridge,owner:ExtendedSessionOwner,fleet:Fleet,guard:StationActivationGuard}
impl PreparedStationActivation{
    pub(crate) fn bridge(&self)->&GlobalSessionBridge{&self.bridge}
    pub(crate) fn owner(&self)->&ExtendedSessionOwner{&self.owner}
    pub(crate) fn fleet(&self)->&Fleet{&self.fleet}
    pub(crate) fn into_quarantined(self)->(GlobalSessionBridge,ExtendedSessionOwner,Fleet,StationActivationGuard){
        (self.bridge,self.owner,self.fleet,self.guard)
    }
}
/// Ephemeral exact quarantine owner seal. Not a second session/state or
/// saved catalogue. It proves nothing about visible native geometry yet.
/// The staged pair must not tick the bridge, advance time, expose input,
/// purchase or save. Current actual proof additionally closes that gate.
pub(crate) struct StationActivationGuard{
    guard_id:Arc<()>,lifetime:Arc<()>,world:WorldIdentity,source:u64,time:WorldTimeSnapshot,stage:StationStage,
    objects:ObjectPresentationStamp,station_terms:Vec<u8>,model_tag:u64,model_terms:Vec<u8>,
    wallet:Vec<u8>,garage:Vec<u8>,combined_industry:bool,
}
impl StationActivationGuard{
    fn new(owner:&ExtendedSessionOwner,bridge:&GlobalSessionBridge,fleet:&Fleet,asset_root:&Path,bank:&VerifiedHdFleetModelBank)->Result<Self,String>{
        let read=owner.station_read(bridge)?;
        let time=bridge.confirmed_world_time().ok_or("actual station activation time missing")?;
        let objects=bridge.confirmed_object_read().and_then(|r|r.presentation_stamp()).ok_or("actual station activation object frontier missing")?;
        let selection=owner.station_selection().ok_or("actual station activation selection missing")?;
        if !owner.station_activation_pending||!bridge.station_solo_pending()||bridge.station_solo_world()!=Some(owner.world)
            ||read.confirmed_frame()!=0||bridge.extended_active_frame().is_some()
            ||!selection.matches_verified_fleet_bank(asset_root,bank)||fleet.hd_wood_world()!=Some(owner.world)
            ||fleet.selected_profile().is_some()||fleet.seated()||fleet.garage_open(){return Err("actual station activation quarantine is not pristine".into());}
        Ok(Self{guard_id:Arc::new(()),lifetime:read.authority_lifetime().clone(),world:owner.world,source:read.source_sequence(),time,stage:read.paid_stage(),objects,
            station_terms:selection.frozen_bytes().to_vec(),model_tag:selection.fleet_model_tag(),model_terms:selection.fleet_model_terms().to_vec(),
            wallet:activation_wallet_stamp(bridge)?,garage:activation_garage_stamp(owner,fleet)?,
            combined_industry:owner.combined_station_industry_enabled()})
    }
    pub(crate) fn world(&self)->WorldIdentity{self.world}
    pub(crate) fn stage(&self)->StationStage{self.stage}
    pub(crate) fn source(&self)->u64{self.source}
    pub(crate) fn confirmed_frame(&self)->u64{self.time.confirmed_frame}
    pub(crate) fn model_tag(&self)->u64{self.model_tag}
    pub(crate) fn station_terms(&self)->&[u8]{&self.station_terms}
    pub(crate) fn combined_station_industry_enabled(&self)->bool{self.combined_industry}
    pub(crate) fn matches_current(&self,owner:&ExtendedSessionOwner,bridge:&GlobalSessionBridge,fleet:&Fleet,asset_root:&Path,bank:&VerifiedHdFleetModelBank)->bool{
        let Ok(read)=owner.station_read(bridge)else{return false;};let Some(selection)=owner.station_selection()else{return false;};
        owner.station_activation_pending&&bridge.station_solo_pending()&&bridge.station_solo_world()==Some(self.world)
            &&owner.combined_station_industry_enabled()==self.combined_industry
            &&read.world()==self.world&&Arc::ptr_eq(read.authority_lifetime(),&self.lifetime)
            &&read.source_sequence()==self.source&&read.paid_stage()==self.stage&&read.confirmed_frame()==0
            &&bridge.extended_active_frame().is_none()&&bridge.confirmed_world_time()==Some(self.time)
            &&bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())==Some(self.objects)
            &&selection.frozen_bytes()==self.station_terms.as_slice()&&selection.fleet_model_tag()==self.model_tag
            &&selection.fleet_model_terms()==self.model_terms.as_slice()&&selection.matches_verified_fleet_bank(asset_root,bank)
            &&fleet.hd_wood_world()==Some(self.world)&&fleet.selected_profile().is_none()&&!fleet.seated()&&!fleet.garage_open()
            &&activation_wallet_stamp(bridge).is_ok_and(|s|s==self.wallet)&&activation_garage_stamp(owner,fleet).is_ok_and(|s|s==self.garage)
    }
}
fn activation_wallet_stamp(bridge:&GlobalSessionBridge)->Result<Vec<u8>,String>{
    let e=bridge.economy().ok_or("actual station activation wallet missing")?;
    if !(1..=14).contains(&e.tools().len()){return Err("invalid actual station tool catalogue".into());}
    let (a,b,c)=e.persistence_terms();
    let bits=[a.to_bits(),b.to_bits(),c.to_bits(),e.area().to_bits(),e.balance().to_bits()];
    let owned:Vec<bool>=(0..e.tools().len()).map(|i|e.is_owned(i)).collect();
    let mut stamp=postcard::to_stdvec(&(bits,e.selected_index(),owned)).map_err(|e|e.to_string())?;
    // In the explicit compact station selection, quarantine also seals the
    // actual paid rounding remainder. Old ephemeral station stamp unchanged.
    if let Some((value,correction))=e.compact_paid_area_bits(){
        stamp.extend(b"CompactStationPaidFrontierV1\0");
        stamp.extend(value.to_le_bytes());stamp.extend(correction.to_le_bytes());
    }
    Ok(stamp)
}
fn activation_garage_stamp(owner:&ExtendedSessionOwner,fleet:&Fleet)->Result<Vec<u8>,String>{
    let profile=owner.fleet_profile().ok_or("actual station Fleet profile missing")?;
    let machine=global_extended_checkpoint::paid_fleet_factors_for_profiles(&owner.profiles,owner.research.as_ref())?;
    let proof=fleet.garage_ledger()?;
    if !proof.matches_researched_profile(profile,machine)||fleet.research_machine_factors()!=machine{
        return Err("actual station prepared Garage proof differs".into());
    }
    postcard::to_stdvec(&proof.checkpoint_record()).map_err(|e|e.to_string())
}
/// Final actual native readiness seal: native current physical Base/paid
/// roots, actual installed Fleet model bank and the current HD stationary
/// collision read must all be checked together by the central quarantined
/// activation. Only the opaque actual native read can create this proof; a
/// bool, asset loading request, local transform or Stage cannot release it.
pub(crate) struct StationActivationProof{guard_id:Arc<()>,lifetime:Arc<()>,world:WorldIdentity,source:u64,time:WorldTimeSnapshot,stage:StationStage,model_tag:u64,combined_industry:bool}
impl StationActivationProof{
    pub(crate) fn from_actual_native_read(
        guard:&StationActivationGuard,read:&crate::native_station_activation::NativeStationActivationRead,
        owner:&ExtendedSessionOwner,bridge:&GlobalSessionBridge,fleet:&Fleet,root:&Path,bank:&VerifiedHdFleetModelBank,
    )->Result<Self,String>{
        if guard.combined_industry{
            return Err("selected combined station requires additional actual industry publication proof".into());
        }
        Self::checked_station(guard,read,owner,bridge,fleet,root,bank)
    }
    /// A combined selected owner cannot pass the station-only constructor.
    /// Check the same current real Base/Fleet/wood proof and the additional
    /// actual canonical industry candidate AND live publication in the very
    /// same quarantined world, Frost, source and confirmed frame.
    pub(crate) fn from_actual_native_combined_read(
        guard:&StationActivationGuard,read:&crate::native_station_activation::NativeStationActivationRead,
        owner:&ExtendedSessionOwner,bridge:&GlobalSessionBridge,fleet:&Fleet,root:&Path,bank:&VerifiedHdFleetModelBank,
        witness:&impl ExtendedSceneWitness,
    )->Result<Self,String>{
        if !guard.combined_industry{return Err("not an explicit combined station activation".into());}
        let proof=Self::checked_station(guard,read,owner,bridge,fleet,root,bank)?;
        let industry=owner.industry().ok_or("actual combined industry owner missing")?;
        let selection=owner.station_selection().ok_or("actual combined station selection missing")?;
        let frost=bridge.surface().ok_or("actual combined Frost missing")?;
        let combined=CombinedStationIndustryRead::new(guard.world,guard.source,guard.time.confirmed_frame,guard.stage,selection,industry,frost);
        if !witness.confirmed_robot_support_profile(&owner.forest,owner.robot_track_profile())
            ||!witness.confirmed_generator_profile(&owner.forest,owner.generator_terms())
            ||!witness.confirmed_combined_station_industry(&combined)||!witness.confirmed_live_combined_station_industry(&combined){
            return Err("actual combined station/industry candidate and live publication proof unavailable".into());
        }
        Ok(proof)
    }
    fn checked_station(
        guard:&StationActivationGuard,read:&crate::native_station_activation::NativeStationActivationRead,
        owner:&ExtendedSessionOwner,bridge:&GlobalSessionBridge,fleet:&Fleet,root:&Path,bank:&VerifiedHdFleetModelBank,
    )->Result<Self,String>{
        if !guard.matches_current(owner,bridge,fleet,root,bank)||!read.matches(guard,owner,bridge,fleet,root,bank){
            return Err("actual current combined native station readiness missing".into());
        }
        Ok(Self{guard_id:guard.guard_id.clone(),lifetime:guard.lifetime.clone(),world:guard.world,
            source:guard.source,time:guard.time,stage:guard.stage,model_tag:guard.model_tag,combined_industry:guard.combined_industry})
    }
    fn matches(&self,guard:&StationActivationGuard)->bool{
        Arc::ptr_eq(&self.guard_id,&guard.guard_id)&&Arc::ptr_eq(&self.lifetime,&guard.lifetime)&&self.world==guard.world
            &&self.source==guard.source&&self.time==guard.time&&self.stage==guard.stage&&self.model_tag==guard.model_tag
            &&self.combined_industry==guard.combined_industry
    }
}
/// One read of the actual selected canonical ledger, rank, balance and
/// active frame. No independent stage state or station-local owner epoch.
pub(crate) struct StationOwnerRead<'a,'p>{
    world:WorldIdentity,lifetime:&'a Arc<()>,selection:&'a FrozenStationSelection,stage:StationStage,
    source:u64,frame:u64,rank:u8,balance:f64,publication:Option<&'a PreparedStationPublication<'p>>,
}
impl StationAuthorityRead for StationOwnerRead<'_,'_>{
    fn authority_lifetime(&self)->&Arc<()>{self.lifetime}
    fn world(&self)->WorldIdentity{self.world}
    fn source_sequence(&self)->u64{self.source}
    fn confirmed_frame(&self)->u64{self.frame}
    fn selected_station_terms(&self)->Option<&[u8]>{Some(self.selection.frozen_bytes())}
    fn paid_stage(&self)->StationStage{self.stage}
    fn engineering_rank(&self)->u8{self.rank}
    fn balance(&self)->f64{self.balance}
    fn support_and_checkpoint_ready(&self,target:StationStage)->bool{
        self.publication.is_some_and(|p|p.matches(self.selection,target,self))
    }
}
#[derive(Resource)]
pub(crate) struct ExtendedSessionOwner {
    profiles:ExtendedProfiles,world:WorldIdentity,forest:ForestWorldIdentity,mode:AuthorityMode,
    // Read back from the actual installed immutable bridge identity, not
    // inferred from a selected filename, current snow or mutable UI flag.
    compact_storage:bool,
    ledger:SharedExternalLedger,industry:Option<IndustryState>,research:Option<GlobalResearch>,
    stats:Option<GlobalProgressStats>,receipts:ProgressBatch,fault:Option<String>,station_activation_pending:bool,
    // One actual selected local Solo reserve, owned by this same typed
    // external/session owner. No mirrored bridge/vehicle/guest reserve.
    jetpack:Option<ConfirmedJetpackReserve>,
    // Exact previously queued V15 immutable row set. Read-only handshake
    // history, not another industry owner, wallet or saved checkpoint.
    host_industry_topology_offer:Option<(crate::transport::SessionBinding,IndustryStructuralRead)>,
    host_hd_combined_topology_offer:Option<(crate::transport::SessionBinding,HdCombinedStaticRead)>,
}
/// Synchronous capture alternative; Compact borrows the same real mask
/// and cannot escape through the historical owned leaf-checkpoint API.
enum CapturedExtended<'a>{
    Legacy(ExtendedCheckpoint),
    Compact(CompactExtendedCheckpointRead<'a>),
    CompactHost(CompactExtendedCheckpointRead<'a>),
}
impl ExtendedSessionOwner {
    pub(crate) fn fresh_solo(start:&SessionStart<'_>,selection:ExtendedSelection)->Result<PreparedExtendedSession,String>{
        Self::fresh_solo_selected(start,selection,false)
    }
    pub(crate) fn fresh_solo_with_storage_power(start:&SessionStart<'_>,selection:ExtendedSelection)->Result<PreparedExtendedSession,String>{
        Self::fresh_solo_selected(start,selection,true)
    }
    /// Explicit timed local Solo V7, existing original normal plan if
    /// selected. Use PreparedStationProfile.with_jetpack_selected for the
    /// separate actual original Station/combined scene. No native default.
    pub(crate) fn fresh_solo_with_jetpack(start:&SessionStart<'_>,selection:ExtendedSelection,storage_power:bool,compact_storage:bool,
        normal:Option<(&NormalHomebasePlan,&VerifiedOwnerTreeBank)>)->Result<PreparedExtendedSession,String>{
        let mut profiles=match normal{
            Some((plan,bank)) if !storage_power=>load_normal_profiles(start,selection,plan,bank)?,
            Some(_)=>return Err("selected normal Jetpack with storage needs prepared combined Station".into()),
            None=>load_profiles_with_storage(start,selection,storage_power)?,
        };
        select_jetpack_profile(start,&mut profiles)?;
        Self::fresh_solo_from_profiles_mode(start,profiles,compact_storage)
    }
    pub(crate) fn resume_selected_solo_with_jetpack(start:&SessionStart<'_>,path:&Path,selection:ExtendedSelection,storage_power:bool,
        compact_storage:bool,normal:Option<(&NormalHomebasePlan,&VerifiedOwnerTreeBank)>,minimum_source:u64,witness:&impl ExtendedSceneWitness)
        ->Result<PreparedExtendedSession,String>{
        let mut profiles=match normal{
            Some((plan,bank)) if !storage_power=>load_normal_profiles(start,selection,plan,bank)?,
            Some(_)=>return Err("selected normal Jetpack with storage needs prepared combined Station".into()),
            None=>load_profiles_with_storage(start,selection,storage_power)?,
        };
        select_jetpack_profile(start,&mut profiles)?;
        if compact_storage{Self::resume_selected_compact_solo_from_profiles(start,path,profiles,minimum_source,witness)}
        else{Self::resume_selected_solo_from_profiles(start,path,profiles,minimum_source,witness)}
    }
    fn fresh_solo_selected(start:&SessionStart<'_>,selection:ExtendedSelection,storage_power:bool)->Result<PreparedExtendedSession,String>{
        let profiles=load_profiles_with_storage(start,selection,storage_power)?;
        Self::fresh_solo_from_profiles(start,profiles)
    }
    /// Actual selected new normal Solo only. The same bridge/clock/wallet
    /// owns all gameplay; the scene adds only its immutable world binding.
    pub(crate) fn fresh_normal_solo(start:&SessionStart<'_>,selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank)
        ->Result<PreparedExtendedSession,String>{
        let profiles=load_normal_profiles(start,selection,plan,bank)?;
        Self::fresh_solo_from_profiles(start,profiles)
    }
    /// Explicit separately selected schema-5 source. Native must install
    /// actual original HD+Fleet support/scene before enabling this route;
    /// the existing production Normal constructor stays unchanged.
    pub(crate) fn prepare_station_profile(start:&SessionStart<'_>,selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,
        fleet_bank:&VerifiedHdFleetModelBank)->Result<PreparedStationProfile,String>{
        let profiles=load_station_profiles(start,selection,plan,bank,fleet_bank)?;
        let root=start.asset_root.canonicalize().map_err(|e|e.to_string())?;
        Ok(PreparedStationProfile{profiles,forest:start.profile.identity().clone(),root,plan:plan.clone()})
    }
    /// Explicit schema-6 mixed selection. The same normal original plan,
    /// HD/Fleet banks and price/research profile are selected once; the
    /// existing industry and electrical storage have real same-owner
    /// terms. Later activation requires an independent current combined
    /// scene witness, not a station-only readiness boolean.
    pub(crate) fn prepare_combined_station_profile(start:&SessionStart<'_>,selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,
        fleet_bank:&VerifiedHdFleetModelBank)->Result<PreparedStationProfile,String>{
        let profiles=load_station_profiles_mode(start,selection,plan,bank,fleet_bank,true)?;
        let root=start.asset_root.canonicalize().map_err(|e|e.to_string())?;
        Ok(PreparedStationProfile{profiles,forest:start.profile.identity().clone(),root,plan:plan.clone()})
    }
    pub(crate) fn fresh_station_solo(start:&SessionStart<'_>,selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,
        fleet_bank:&VerifiedHdFleetModelBank)->Result<PreparedExtendedSession,String>{
        let profile=Self::prepare_station_profile(start,selection,plan,bank,fleet_bank)?;
        Self::fresh_station_solo_prepared(start,profile,bank,fleet_bank)
    }
    pub(crate) fn fresh_station_solo_prepared(start:&SessionStart<'_>,profile:PreparedStationProfile,bank:&VerifiedOwnerTreeBank,
        fleet_bank:&VerifiedHdFleetModelBank)->Result<PreparedExtendedSession,String>{
        if profile.robot_track_profile().is_some(){return Err("selected original robot tracks require explicit compact Solo slot".into());}
        profile.validate_context(start,bank,fleet_bank)?;
        Self::fresh_solo_from_profiles(start,profile.profiles)
    }
    pub(crate) fn fresh_compact_solo(start:&SessionStart<'_>,selection:ExtendedSelection,storage_power:bool)->Result<PreparedExtendedSession,String>{
        let profiles=load_profiles_with_storage(start,selection,storage_power)?;
        Self::fresh_solo_from_profiles_mode(start,profiles,true)
    }
    pub(crate) fn fresh_compact_normal_solo(start:&SessionStart<'_>,selection:ExtendedSelection,plan:&NormalHomebasePlan,
        bank:&VerifiedOwnerTreeBank)->Result<PreparedExtendedSession,String>{
        let profiles=load_normal_profiles(start,selection,plan,bank)?;
        Self::fresh_solo_from_profiles_mode(start,profiles,true)
    }
    /// Exact same prepared original station selection and model-bank proof.
    /// The returned owner still requires finish_station plus current native
    /// StationActivationGuard verification before any gameplay tick.
    pub(crate) fn fresh_compact_station_solo_prepared(start:&SessionStart<'_>,profile:PreparedStationProfile,
        bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank)->Result<PreparedExtendedSession,String>{
        profile.validate_context(start,bank,fleet_bank)?;
        Self::fresh_solo_from_profiles_mode(start,profile.profiles,true)
    }
    fn fresh_solo_from_profiles(start:&SessionStart<'_>,profiles:ExtendedProfiles)->Result<PreparedExtendedSession,String>{
        Self::fresh_solo_from_profiles_mode(start,profiles,false)
    }
    fn fresh_solo_from_profiles_mode(start:&SessionStart<'_>,profiles:ExtendedProfiles,compact_storage:bool)
        ->Result<PreparedExtendedSession,String>{
        let ctx=context(start);
        let mut bridge=if compact_storage{
            GlobalSessionBridge::fresh_compact_extended_solo_with_configured(start,profiles.configured_heat,|actual|
                if profiles.paged_ground{global_extended_checkpoint::validated_paged_compact_extended_identity(&ctx,actual,&profiles,PagedExtendedMode::Solo)}
                else{global_extended_checkpoint::validated_compact_extended_identity(&ctx,actual,&profiles)})?
        }else{
            GlobalSessionBridge::fresh_extended_solo_with_configured(start,profiles.configured_heat,|actual|
                global_extended_checkpoint::validated_extended_identity(&ctx,actual,&profiles))?
        };
        if bridge.compact_extended_selected()!=compact_storage||bridge.paged_ground_selected()!=profiles.paged_ground{return Err("actual extended storage identity differs from explicit selection".into());}
        let owner=Self::from_fresh(&mut bridge,profiles)?;
        Ok(PreparedExtendedSession{bridge,owner,saved_garage:None})
    }
    pub(crate) fn fresh_host_scoped(start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection)->Result<PreparedExtendedSession,String> {
        let profiles=load_profiles(start,selection)?;let ctx=context(start);
        let mut bridge=GlobalSessionBridge::fresh_extended_host_scoped_with_configured(start,address,scope,profiles.configured_heat,|actual|
            global_extended_checkpoint::validated_extended_identity(&ctx,actual,&profiles))?;
        let owner=Self::from_fresh(&mut bridge,profiles)?;
        Ok(PreparedExtendedSession{bridge,owner,saved_garage:None})
    }
    /// Explicit non-HD compact-network Extended fresh Host using real
    /// frozen configured/Fleet/research/time terms and actual single owner.
    pub(crate) fn fresh_compact_host_scoped(start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection)->Result<PreparedExtendedSession,String>{
        let profiles=load_profiles(start,selection)?;
        Self::fresh_compact_host_from_profiles(start,address,scope,profiles)
    }
    /// Distinct selected mandatory-topology matching-build Host. The opaque
    /// V15 identity automatically activates its real lane before the bridge
    /// can be returned or its first controls/network poll can occur.
    pub(crate) fn fresh_compact_host_v15_scoped(start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection)->Result<PreparedExtendedSession,String>{
        let profiles=load_network_topology_profiles(start,selection)?;
        Self::fresh_compact_host_from_profiles(start,address,scope,profiles)
    }
    /// Fresh selected original HD network Host, no earlier save or migration.
    /// Returned preparation remains dormant until real native proof.
    pub(crate) fn fresh_compact_hd_network_host_scoped(start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank)->Result<PreparedExtendedSession,String>{
        let profiles=load_hd_network_profiles(start,selection,plan,bank)?;
        Self::fresh_compact_host_from_profiles(start,address,scope,profiles)
    }
    /// Explicit new V17 matching-build original combined profile. This is
    /// dormant source preparation only; no native launch/menu registration.
    pub(crate) fn fresh_compact_hd_combined_host_scoped(start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,
        tracks:&VerifiedRobotTrackSource)->Result<PreparedExtendedSession,String>{
        let profiles=load_hd_combined_network_profiles(start,selection,plan,bank,fleet_bank,tracks)?;
        Self::fresh_compact_host_from_profiles(start,address,scope,profiles)
    }
    /// Explicit new V19 selected generator-inclusive Host. Independently
    /// validate the root before opening any socket/authority.
    pub(crate) fn fresh_compact_hd_combined_generator_host_scoped(start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,
        tracks:&VerifiedRobotTrackSource,expected:FrozenGasGeneratorTerms)->Result<PreparedExtendedSession,String>{
        let profiles=load_hd_combined_generator_network_profiles(start,selection,plan,bank,fleet_bank,tracks,expected)?;
        Self::fresh_compact_host_from_profiles(start,address,scope,profiles)
    }
    /// New explicitly selected paged network/slot domain. Product/candidate
    /// selectors must supply this choice; it is not inferred from dimension,
    /// filename, presence of the generator or an old V19 invitation.
    pub(crate) fn fresh_paged_hd_combined_generator_host_scoped(start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,
        tracks:&VerifiedRobotTrackSource,expected:FrozenGasGeneratorTerms)->Result<PreparedExtendedSession,String>{
        let mut profiles=load_hd_combined_generator_network_profiles(start,selection,plan,bank,fleet_bank,tracks,expected)?;
        profiles.paged_ground=true;
        Self::fresh_compact_host_from_profiles(start,address,scope,profiles)
    }
    pub(crate) fn fresh_paged_hd_combined_local_split_host(start:&SessionStart<'_>,
        selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,
        tracks:&VerifiedRobotTrackSource,expected:FrozenGasGeneratorTerms)->Result<PreparedExtendedSession,String>{
        let mut profiles=load_hd_combined_generator_network_profiles(start,selection,plan,bank,fleet_bank,tracks,expected)?;
        profiles.local_split=true;profiles.paged_ground=true;let ctx=context(start);
        let mut bridge=GlobalSessionBridge::fresh_compact_extended_local_split(start,|actual|
            global_extended_checkpoint::validated_paged_compact_extended_identity(&ctx,actual,&profiles,PagedExtendedMode::LocalSplit))?;
        let owner=Self::from_fresh(&mut bridge,profiles)?;Ok(PreparedExtendedSession{bridge,owner,saved_garage:None})
    }
    pub(crate) fn fresh_compact_hd_combined_local_split_host(start:&SessionStart<'_>,
        selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,
        tracks:&VerifiedRobotTrackSource,expected:FrozenGasGeneratorTerms)->Result<PreparedExtendedSession,String>{
        let mut profiles=load_hd_combined_generator_network_profiles(start,selection,plan,bank,fleet_bank,tracks,expected)?;
        profiles.local_split=true;let ctx=context(start);
        let mut bridge=GlobalSessionBridge::fresh_compact_extended_local_split(start,|actual|
            global_extended_checkpoint::validated_compact_extended_network_identity(&ctx,actual,&profiles))?;
        let owner=Self::from_fresh(&mut bridge,profiles)?;Ok(PreparedExtendedSession{bridge,owner,saved_garage:None})
    }
    fn fresh_compact_host_from_profiles(start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,
        profiles:ExtendedProfiles)->Result<PreparedExtendedSession,String>{
        let ctx=context(start);
        let mut bridge=GlobalSessionBridge::fresh_compact_extended_host_scoped_with_configured(start,address,scope,
            profiles.configured_heat,|actual|
                if profiles.paged_ground{global_extended_checkpoint::validated_paged_compact_extended_identity(&ctx,actual,&profiles,PagedExtendedMode::Host)}
                else{global_extended_checkpoint::validated_compact_extended_network_identity(&ctx,actual,&profiles)})?;
        if !bridge.compact_extended_network_selected()||bridge.industry_topology_selected()!=profiles.network_industry_topology_v15
            ||bridge.paged_ground_selected()!=profiles.paged_ground{
            return Err("actual compact extended Host immutable topology identity missing".into());}
        let owner=Self::from_fresh(&mut bridge,profiles)?;
        Ok(PreparedExtendedSession{bridge,owner,saved_garage:None})
    }
    /// Guest authenticates profile only, never creates a native owner.
    pub(crate) fn join_guest(start:&SessionStart<'_>,ticket:JoinTicket,selection:ExtendedSelection)->Result<GlobalSessionBridge,String>{
        Self::join_guest_with_fleet_profile(start,ticket,selection).map(|(bridge,_)|bridge)
    }
    /// Guest receives only the same immutable fleet profile whose frozen
    /// terms were just validated by the authenticated read-only bridge.
    /// No local mutable Fleet, Garage, wallet or extended owner.
    pub(crate) fn join_guest_with_fleet_profile(start:&SessionStart<'_>,ticket:JoinTicket,selection:ExtendedSelection)
        ->Result<(GlobalSessionBridge,Option<FleetProfiles>),String>{
        let profiles=load_profiles(start,selection)?;let ctx=context(start);
        let bridge=GlobalSessionBridge::join_extended_guest_with_configured(start,ticket,profiles.configured_heat,|actual|
            global_extended_checkpoint::validated_extended_identity(&ctx,actual,&profiles))?;
        Ok((bridge,profiles.fleet))
    }
    /// Read-only matching compact-network Guest validates independently
    /// frozen terms before connecting. Only immutable actual Fleet profile
    /// data returns for presentation, never a Guest Garage/ledger/wallet.
    pub(crate) fn join_compact_guest_with_fleet_profile(start:&SessionStart<'_>,ticket:JoinTicket,selection:ExtendedSelection)
        ->Result<(GlobalSessionBridge,Option<FleetProfiles>),String>{
        let profiles=load_profiles(start,selection)?;let ctx=context(start);
        let bridge=GlobalSessionBridge::join_compact_extended_guest_with_configured(start,ticket,profiles.configured_heat,|actual|
            global_extended_checkpoint::validated_compact_extended_network_identity(&ctx,actual,&profiles))?;
        if !bridge.compact_extended_network_selected(){return Err("actual compact extended Guest identity missing".into());}
        Ok((bridge,profiles.fleet))
    }
    /// Explicit matching-build V14 joins the same actual typed compact
    /// Extended world, deriving frozen industry terms from exactly the
    /// independently validated selected profile. No Guest owner/ledger.
    pub(crate) fn join_compact_guest_with_industry_read(start:&SessionStart<'_>,ticket:JoinTicket,selection:ExtendedSelection)
        ->Result<(GlobalSessionBridge,Option<FleetProfiles>,GuestIndustryRead),String>{
        let profiles=load_profiles(start,selection)?;let ctx=context(start);
        let settings=profiles.industry.as_ref().ok_or("V14 requires actual selected industry catalogue")?;
        if !profiles.world_time{return Err("V14 requires canonical world time".into());}
        let mut bridge=GlobalSessionBridge::join_compact_extended_guest_with_configured(start,ticket,profiles.configured_heat,|actual|
            global_extended_checkpoint::validated_compact_extended_network_identity(&ctx,actual,&profiles))?;
        let world=bridge.extended_world_identity().ok_or("actual compact Extended Guest world missing")?;
        if !bridge.compact_extended_network_selected(){return Err("actual compact Extended Guest identity missing".into());}
        let terms=IndustryViewTerms::new(world,bridge.profile().identity(),settings)?;
        bridge.enable_industry_view_v14()?;
        Ok((bridge,profiles.fleet,GuestIndustryRead{terms,frontier:None,visible:None}))
    }
    /// Mandatory V15 Guest alongside the optional V14 panel if requested.
    /// Both use the same validated immutable selected catalogue; neither
    /// creates a mutable Guest industry, wallet, ledger or second bridge.
    pub(crate) fn join_compact_guest_with_industry_topology(start:&SessionStart<'_>,ticket:JoinTicket,selection:ExtendedSelection,view_v14:bool)
        ->Result<(GlobalSessionBridge,Option<FleetProfiles>,Option<GuestIndustryRead>,GuestIndustryTopologyRead),String>{
        // Independently derive mandatory salt from the same real frozen
        // selection BEFORE ticket/profile validation and any connection.
        let profiles=load_network_topology_profiles(start,selection)?;let ctx=context(start);
        let settings=profiles.industry.as_ref().ok_or("V15 requires actual selected industry catalogue")?;
        if !profiles.world_time{return Err("V15 requires canonical world time".into());}
        let mut bridge=GlobalSessionBridge::join_compact_extended_guest_with_configured(start,ticket,profiles.configured_heat,|actual|
            global_extended_checkpoint::validated_compact_extended_network_identity(&ctx,actual,&profiles))?;
        let world=bridge.extended_world_identity().ok_or("actual compact Extended Guest world missing")?;
        if !bridge.compact_extended_network_selected()||!bridge.industry_topology_selected(){return Err("actual immutable mandatory V15 Guest identity missing".into());}
        let terms=IndustryViewTerms::new(world,bridge.profile().identity(),settings)?;
        let panel=if view_v14{
            bridge.enable_industry_view_v14()?;
            Some(GuestIndustryRead{terms:terms.clone(),frontier:None,visible:None})
        }else{None};
        Ok((bridge,profiles.fleet,panel,GuestIndustryTopologyRead{terms,candidate:None}))
    }
    /// Independently verify the same immutable original bank/plan before
    /// connecting. Guest never owns a local wallet/ledger, and the returned
    /// bridge cannot advance or send gameplay until native proof releases it.
    pub(crate) fn join_compact_hd_network_guest(start:&SessionStart<'_>,ticket:JoinTicket,selection:ExtendedSelection,
        plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank)->Result<GlobalSessionBridge,String>{
        let profiles=load_hd_network_profiles(start,selection,plan,bank)?;let ctx=context(start);
        let bridge=GlobalSessionBridge::join_compact_extended_guest_with_configured(start,ticket,profiles.configured_heat,|actual|
            global_extended_checkpoint::validated_compact_extended_network_identity(&ctx,actual,&profiles))?;
        let expected=profiles.network_hd_scene.as_ref().map(|s|(s.homebase_selection(),s.tree_profile_tag()));
        if !bridge.hd_network_quarantined()||bridge.role()!=SessionRole::Guest
            ||bridge.hd_network_scene_selection().map(|(_,plan,tag)|(plan,tag))!=expected{
            return Err("foreign original HD network Guest identity".into());
        }
        Ok(bridge)
    }
    /// Verify the actual frozen E289 V17 profile before revealing the
    /// invitation capability to a native join. No socket, ledger, Frost or
    /// live owner is created here; the real constructor repeats this check.
    pub(crate) fn validate_selected_hd_combined_guest_world(start:&SessionStart<'_>,claimed:WorldIdentity,
        plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,
        tracks:&VerifiedRobotTrackSource)->Result<WorldIdentity,String>{
        if start.profile.selected_size().is_none(){return Err("E289 invitation requires selected actual world size".into());}
        let selection=ExtendedSelection{industry:true,research:Some(ResearchProfileSource::Balancing),fleet:true,
            progress_stats:true,world_time:true,configured_heat:true};
        let profiles=load_hd_combined_network_profiles(start,selection,plan,bank,fleet_bank,tracks)?;
        let config=ForestEconomy::load_for_extended(start.asset_root,profiles.configured_heat)?;
        let identity=global_extended_checkpoint::validated_compact_extended_network_identity(&context(start),&config,&profiles)?;
        Ok(crate::global_coop_adapter::GlobalCoopWorld::for_extended_network(start.profile,&config,start.story_settings,claimed,identity)?.network())
    }
    /// Same independent deterministic V2 invitation profile preflight for
    /// V19. No token, socket, mutable Guest wallet or local generator.
    pub(crate) fn validate_selected_hd_combined_generator_guest_world(start:&SessionStart<'_>,claimed:WorldIdentity,
        plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,
        tracks:&VerifiedRobotTrackSource,expected:FrozenGasGeneratorTerms)->Result<WorldIdentity,String>{
        if start.profile.selected_size().is_none(){return Err("V19 invitation requires selected actual world size".into());}
        let selection=ExtendedSelection{industry:true,research:Some(ResearchProfileSource::Balancing),fleet:true,
            progress_stats:true,world_time:true,configured_heat:true};
        let profiles=load_hd_combined_generator_network_profiles(start,selection,plan,bank,fleet_bank,tracks,expected)?;
        let config=ForestEconomy::load_for_extended(start.asset_root,profiles.configured_heat)?;
        let identity=global_extended_checkpoint::validated_compact_extended_network_identity(&context(start),&config,&profiles)?;
        Ok(crate::global_coop_adapter::GlobalCoopWorld::for_extended_network(start.profile,&config,start.story_settings,claimed,identity)?.network())
    }
    /// Matching Guest immutable source preparation, not a local payable
    /// session. Existing V15-only topology readers cannot release this role.
    pub(crate) fn join_compact_hd_combined_guest(start:&SessionStart<'_>,ticket:JoinTicket,selection:ExtendedSelection,
        plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,tracks:&VerifiedRobotTrackSource)
        ->Result<(GlobalSessionBridge,HdCombinedGuestTerms),String>{
        let profiles=load_hd_combined_network_profiles(start,selection,plan,bank,fleet_bank,tracks)?;let ctx=context(start);
        let bridge=GlobalSessionBridge::join_compact_extended_guest_with_configured(start,ticket,profiles.configured_heat,|actual|
            global_extended_checkpoint::validated_compact_extended_network_identity(&ctx,actual,&profiles))?;
        if !bridge.hd_network_quarantined()||bridge.role()!=SessionRole::Guest||!matches_hd_combined_terms(&profiles,&bridge)?{
            return Err("foreign actual combined original HD Guest source".into());
        }
        let world=bridge.extended_world_identity().ok_or("actual combined HD Guest world missing")?;
        Ok((bridge,HdCombinedGuestTerms{world,profiles}))
    }
    /// V19 requires independent actual generator/robot power terms, and
    /// never rounds a V17 invitation or save into a new network role.
    pub(crate) fn join_compact_hd_combined_generator_guest(start:&SessionStart<'_>,ticket:JoinTicket,selection:ExtendedSelection,
        plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,tracks:&VerifiedRobotTrackSource,
        expected:FrozenGasGeneratorTerms)->Result<(GlobalSessionBridge,HdCombinedGuestTerms),String>{
        let profiles=load_hd_combined_generator_network_profiles(start,selection,plan,bank,fleet_bank,tracks,expected)?;let ctx=context(start);
        let bridge=GlobalSessionBridge::join_compact_extended_guest_with_configured(start,ticket,profiles.configured_heat,|actual|
            global_extended_checkpoint::validated_compact_extended_network_identity(&ctx,actual,&profiles))?;
        if !bridge.hd_network_quarantined()||bridge.role()!=SessionRole::Guest||!matches_hd_combined_terms(&profiles,&bridge)?{
            return Err("foreign actual generator-inclusive original HD Guest source".into());
        }
        let world=bridge.extended_world_identity().ok_or("actual combined V19 Guest world missing")?;
        Ok((bridge,HdCombinedGuestTerms{world,profiles}))
    }
    pub(crate) fn join_paged_hd_combined_generator_guest(start:&SessionStart<'_>,ticket:JoinTicket,selection:ExtendedSelection,
        plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,tracks:&VerifiedRobotTrackSource,
        expected:FrozenGasGeneratorTerms)->Result<(GlobalSessionBridge,HdCombinedGuestTerms),String>{
        let mut profiles=load_hd_combined_generator_network_profiles(start,selection,plan,bank,fleet_bank,tracks,expected)?;
        profiles.paged_ground=true;let ctx=context(start);
        let bridge=GlobalSessionBridge::join_compact_extended_guest_with_configured(start,ticket,profiles.configured_heat,|actual|
            global_extended_checkpoint::validated_paged_compact_extended_identity(&ctx,actual,&profiles,PagedExtendedMode::Host))?;
        if !bridge.hd_network_quarantined()||bridge.role()!=SessionRole::Guest||!matches_hd_combined_terms(&profiles,&bridge)?{
            return Err("foreign actual paged generator-inclusive Guest source".into());
        }
        let world=bridge.extended_world_identity().ok_or("actual paged Guest world missing")?;
        Ok((bridge,HdCombinedGuestTerms{world,profiles}))
    }
    pub(crate) fn validate_selected_paged_hd_combined_guest_world(start:&SessionStart<'_>,claimed:WorldIdentity,
        plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,
        tracks:&VerifiedRobotTrackSource,expected:FrozenGasGeneratorTerms)->Result<WorldIdentity,String>{
        let selection=ExtendedSelection{industry:true,research:Some(ResearchProfileSource::Balancing),fleet:true,
            progress_stats:true,world_time:true,configured_heat:true};
        let mut profiles=load_hd_combined_generator_network_profiles(start,selection,plan,bank,fleet_bank,tracks,expected)?;
        profiles.paged_ground=true;
        let config=ForestEconomy::load_for_extended(start.asset_root,profiles.configured_heat)?;
        let identity=global_extended_checkpoint::validated_paged_compact_extended_identity(&context(start),&config,&profiles,PagedExtendedMode::Host)?;
        Ok(crate::global_coop_adapter::GlobalCoopWorld::for_extended_network(start.profile,&config,start.story_settings,claimed,identity)?.network())
    }
    fn from_fresh(bridge:&mut GlobalSessionBridge,profiles:ExtendedProfiles)->Result<Self,String> {
        let world=bridge.extended_world_identity().ok_or("missing actual extended world")?;
        let mode=role(bridge)?;let forest=bridge.profile().identity().clone();
        let economy=bridge.economy().ok_or("missing actual normal wallet")?;
        let frost=bridge.surface().ok_or("missing actual fine frost")?;
        let frontier=bridge.source_sequence().ok_or("missing canonical source frontier")?;
        let compact_storage=bridge.compact_extended_selected();
        let combined=profiles.hd_combined_network_selected();
        if !matches_hd_combined_terms(&profiles,bridge)?||combined&&(mode!=AuthorityMode::NormalHost||!bridge.hd_network_quarantined()){
            return Err("foreign actual combined HD Host source/quarantine".into());
        }
        if bridge.industry_topology_selected()!=profiles.network_industry_topology_v15
            ||bridge.compact_extended_network_selected()!=(compact_storage&&mode==AuthorityMode::NormalHost)
            ||frost.is_compact()!=compact_storage||economy.compact_paid_area_bits().is_some()!=compact_storage
            ||frontier!=0||economy.area()!=0.0||economy.sandbox()||economy.configured_heat_enabled()!=profiles.configured_heat
            ||!combined&&(profiles.normal_scene.is_some()||profiles.jetpack.is_some())&&mode!=AuthorityMode::NormalSolo
            ||bridge.fault().is_some()
            ||profiles.world_time!=bridge.confirmed_world_time().is_some()
            ||bridge.confirmed_world_time().is_some_and(|t|t.confirmed_frame!=0) {
            return Err("fresh extension requires actual unstarted normal bridge".into());
        }
        let ledger=SharedExternalLedger::fresh(world,&forest,economy,&profiles)?;
        let view=PassiveOwner{world,forest:&forest,profile:bridge.profile(),mode,frontier,frost,economy,ledger:&ledger,
            clock:FrameClock{tick:0,elapsed_s:0.0},receipts:&[]};
        let mut industry=profiles.industry.as_ref().map(|p|IndustryState::new(p.clone(),&view)).transpose()?;
        if profiles.storage_power{
            if mode!=AuthorityMode::NormalSolo&&!combined{return Err("storage power needs actual local Solo".into());}
            industry.as_mut().ok_or("actual storage industry missing")?.enable_storage_power()?;
        }
        let research=profiles.research.as_ref().map(|p|GlobalResearch::new(p.clone(),&view)).transpose()?;
        let stats=profiles.progress_stats.then(||GlobalProgressStats::new(&view)).transpose()?;
        let station_activation_pending=profiles.station.is_some();
        let state=Self{profiles,world,forest,mode,compact_storage,ledger,industry,research,stats,receipts:ProgressBatch::default(),fault:None,station_activation_pending,jetpack:None,host_industry_topology_offer:None,host_hd_combined_topology_offer:None};
        state.bind_research_consumers(bridge)?;state.check_bridge_binding(bridge)?;Ok(state)
    }
    pub(crate) fn resume_solo(start:&SessionStart<'_>,path:&Path,selection:ExtendedSelection,world:WorldIdentity,
        minimum_source:u64,witness:&impl ExtendedSceneWitness)->Result<PreparedExtendedSession,String>{
        Self::resume_solo_mode(start,path,selection,world,minimum_source,witness,false)
    }
    pub(crate) fn resume_solo_with_storage_power(start:&SessionStart<'_>,path:&Path,selection:ExtendedSelection,world:WorldIdentity,
        minimum_source:u64,witness:&impl ExtendedSceneWitness)->Result<PreparedExtendedSession,String>{
        Self::resume_solo_mode(start,path,selection,world,minimum_source,witness,true)
    }
    fn resume_solo_mode(start:&SessionStart<'_>,path:&Path,selection:ExtendedSelection,world:WorldIdentity,
        minimum_source:u64,witness:&impl ExtendedSceneWitness,storage_power:bool)->Result<PreparedExtendedSession,String>{
        let profiles=load_profiles_with_storage(start,selection,storage_power)?;let ctx=context(start);
        let loaded=global_extended_checkpoint::load_extended_checkpoint(path,&ctx,&profiles,world,
            CheckpointExpectation{minimum_source_sequence:minimum_source,..CheckpointExpectation::solo()},witness)?;
        Self::prepare_loaded_solo(start,profiles,world,loaded)
    }
    pub(crate) fn resume_selected_solo(start:&SessionStart<'_>,path:&Path,selection:ExtendedSelection,
        minimum_source:u64,witness:&impl ExtendedSceneWitness)->Result<PreparedExtendedSession,String>{
        Self::resume_selected_solo_mode(start,path,selection,minimum_source,witness,false)
    }
    pub(crate) fn resume_selected_solo_with_storage_power(start:&SessionStart<'_>,path:&Path,selection:ExtendedSelection,
        minimum_source:u64,witness:&impl ExtendedSceneWitness)->Result<PreparedExtendedSession,String>{
        Self::resume_selected_solo_mode(start,path,selection,minimum_source,witness,true)
    }
    fn resume_selected_solo_mode(start:&SessionStart<'_>,path:&Path,selection:ExtendedSelection,
        minimum_source:u64,witness:&impl ExtendedSceneWitness,storage_power:bool)->Result<PreparedExtendedSession,String>{
        let profiles=load_profiles_with_storage(start,selection,storage_power)?;
        Self::resume_selected_solo_from_profiles(start,path,profiles,minimum_source,witness)
    }
    pub(crate) fn resume_selected_normal_solo(start:&SessionStart<'_>,path:&Path,selection:ExtendedSelection,plan:&NormalHomebasePlan,
        bank:&VerifiedOwnerTreeBank,minimum_source:u64,witness:&impl ExtendedSceneWitness)->Result<PreparedExtendedSession,String>{
        let profiles=load_normal_profiles(start,selection,plan,bank)?;
        Self::resume_selected_solo_from_profiles(start,path,profiles,minimum_source,witness)
    }
    pub(crate) fn resume_selected_station_solo(start:&SessionStart<'_>,path:&Path,selection:ExtendedSelection,plan:&NormalHomebasePlan,
        bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,minimum_source:u64,witness:&impl ExtendedSceneWitness)->Result<PreparedExtendedSession,String>{
        let profile=Self::prepare_station_profile(start,selection,plan,bank,fleet_bank)?;
        Self::resume_selected_station_solo_prepared(start,path,profile,bank,fleet_bank,minimum_source,witness)
    }
    pub(crate) fn resume_selected_station_solo_prepared(start:&SessionStart<'_>,path:&Path,profile:PreparedStationProfile,
        bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,minimum_source:u64,witness:&impl ExtendedSceneWitness)
        ->Result<PreparedExtendedSession,String>{
        if profile.robot_track_profile().is_some(){return Err("selected original robot tracks require explicit compact Solo slot".into());}
        profile.validate_context(start,bank,fleet_bank)?;
        Self::resume_selected_solo_from_profiles(start,path,profile.profiles,minimum_source,witness)
    }
    pub(crate) fn resume_selected_compact_solo(start:&SessionStart<'_>,path:&Path,selection:ExtendedSelection,storage_power:bool,
        minimum_source:u64,witness:&impl ExtendedSceneWitness)->Result<PreparedExtendedSession,String>{
        let profiles=load_profiles_with_storage(start,selection,storage_power)?;
        Self::resume_selected_compact_solo_from_profiles(start,path,profiles,minimum_source,witness)
    }
    pub(crate) fn resume_selected_compact_normal_solo(start:&SessionStart<'_>,path:&Path,selection:ExtendedSelection,plan:&NormalHomebasePlan,
        bank:&VerifiedOwnerTreeBank,minimum_source:u64,witness:&impl ExtendedSceneWitness)->Result<PreparedExtendedSession,String>{
        let profiles=load_normal_profiles(start,selection,plan,bank)?;
        Self::resume_selected_compact_solo_from_profiles(start,path,profiles,minimum_source,witness)
    }
    pub(crate) fn resume_selected_compact_station_solo_prepared(start:&SessionStart<'_>,path:&Path,profile:PreparedStationProfile,
        bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,minimum_source:u64,witness:&impl ExtendedSceneWitness)
        ->Result<PreparedExtendedSession,String>{
        profile.validate_context(start,bank,fleet_bank)?;
        Self::resume_selected_compact_solo_from_profiles(start,path,profile.profiles,minimum_source,witness)
    }
    fn resume_selected_compact_solo_from_profiles(start:&SessionStart<'_>,path:&Path,profiles:ExtendedProfiles,
        minimum_source:u64,witness:&impl ExtendedSceneWitness)->Result<PreparedExtendedSession,String>{
        let ctx=context(start);
        let (world,loaded)=if profiles.paged_ground{
            global_extended_checkpoint::load_selected_paged_compact_extended_checkpoint(path,&ctx,&profiles,
                PagedExtendedMode::Solo,None,minimum_source,witness)?
        }else{global_extended_checkpoint::load_selected_compact_extended_checkpoint(path,&ctx,&profiles,
            minimum_source,COMPACT_EXTENDED_FROST_LIMITS,MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES,witness)?};
        Self::prepare_loaded_compact_solo(start,profiles,world,loaded)
    }
    fn prepare_loaded_compact_solo(start:&SessionStart<'_>,profiles:ExtendedProfiles,world:WorldIdentity,loaded:CompactExtendedLoaded)
        ->Result<PreparedExtendedSession,String>{
        let ctx=context(start);
        let identity=if profiles.paged_ground{global_extended_checkpoint::validated_paged_compact_extended_identity(&ctx,&loaded.core.economy,&profiles,PagedExtendedMode::Solo)?}
            else{global_extended_checkpoint::validated_compact_extended_identity(&ctx,&loaded.core.economy,&profiles)?};
        let CompactExtendedLoaded{core,ledger,industry,research,garage,stats,time,jetpack}=loaded;
        let mut bridge=GlobalSessionBridge::resume_compact_extended_solo(start,identity,world,core,time)?;
        let owner=Self::from_restored(&mut bridge,profiles,world,ledger,industry,research,stats,jetpack)?;
        Ok(PreparedExtendedSession{bridge,owner,saved_garage:garage})
    }
    fn resume_selected_solo_from_profiles(start:&SessionStart<'_>,path:&Path,profiles:ExtendedProfiles,
        minimum_source:u64,witness:&impl ExtendedSceneWitness)->Result<PreparedExtendedSession,String>{
        let ctx=context(start);
        let (world,loaded)=global_extended_checkpoint::load_selected_extended_checkpoint(path,&ctx,&profiles,
            CheckpointExpectation{minimum_source_sequence:minimum_source,..CheckpointExpectation::solo()},witness)?;
        Self::prepare_loaded_solo(start,profiles,world,loaded)
    }
    fn prepare_loaded_solo(start:&SessionStart<'_>,profiles:ExtendedProfiles,world:WorldIdentity,loaded:ExtendedLoaded)
        ->Result<PreparedExtendedSession,String> {
        let ctx=context(start);
        let identity=global_extended_checkpoint::validated_extended_identity(&ctx,&loaded.core.economy,&profiles)?;
        let ExtendedLoaded{core,ledger,industry,research,garage,stats,time,jetpack}=loaded;
        let mut bridge=GlobalSessionBridge::resume_extended_solo(start,identity,world,core,time)?;
        let owner=Self::from_restored(&mut bridge,profiles,world,ledger,industry,research,stats,jetpack)?;
        Ok(PreparedExtendedSession{bridge,owner,saved_garage:garage})
    }
    pub(crate) fn resume_host_scoped(start:&SessionStart<'_>,path:&Path,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection,world:WorldIdentity,minimum_source:u64,witness:&impl ExtendedSceneWitness)
        ->Result<PreparedExtendedSession,String> {
        let profiles=load_profiles(start,selection)?;let ctx=context(start);
        let loaded=global_extended_checkpoint::load_extended_checkpoint(path,&ctx,&profiles,world,
            CheckpointExpectation::host(Some(world),minimum_source),witness)?;
        Self::prepare_loaded_host(start,address,scope,profiles,world,loaded)
    }
    pub(crate) fn resume_selected_host_scoped(start:&SessionStart<'_>,path:&Path,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection,minimum_source:u64,witness:&impl ExtendedSceneWitness)
        ->Result<PreparedExtendedSession,String> {
        let profiles=load_profiles(start,selection)?;let ctx=context(start);
        let (world,loaded)=global_extended_checkpoint::load_selected_extended_checkpoint(path,&ctx,&profiles,
            CheckpointExpectation::host(None,minimum_source),witness)?;
        Self::prepare_loaded_host(start,address,scope,profiles,world,loaded)
    }
    /// Cold actual role-specific typed compact Host restore; outer has
    /// validated the complete ledger/domain and world/peer/source witness,
    /// consumes the same reconstructed wallet rather than replaying spend.
    pub(crate) fn resume_selected_compact_host_scoped(start:&SessionStart<'_>,path:&Path,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection,expected_world:Option<WorldIdentity>,minimum_source:u64,witness:&impl ExtendedSceneWitness)
        ->Result<PreparedExtendedSession,String>{
        let profiles=load_profiles(start,selection)?;
        Self::resume_compact_host_from_profiles(start,path,address,scope,profiles,expected_world,minimum_source,witness)
    }
    /// Cold actual HostV15 only from its independent selected outer magic,
    /// extension, salted immutable profile and full existing typed ledger.
    /// No implicit migration or fallback to an ordinary compact Host save.
    pub(crate) fn resume_selected_compact_host_v15_scoped(start:&SessionStart<'_>,path:&Path,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection,expected_world:Option<WorldIdentity>,minimum_source:u64,witness:&impl ExtendedSceneWitness)
        ->Result<PreparedExtendedSession,String>{
        let profiles=load_network_topology_profiles(start,selection)?;
        Self::resume_compact_host_from_profiles(start,path,address,scope,profiles,expected_world,minimum_source,witness)
    }
    /// Exact same newly selected HD private Host slot only. The bounded
    /// typed outer reader rejects all prior Solo/non-HD/V15 envelopes.
    /// No migration, automatic import or fallback is provided.
    pub(crate) fn resume_selected_compact_hd_network_host_scoped(start:&SessionStart<'_>,path:&Path,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,
        expected_world:Option<WorldIdentity>,minimum_source:u64,witness:&impl ExtendedSceneWitness)
        ->Result<PreparedExtendedSession,String>{
        let profiles=load_hd_network_profiles(start,selection,plan,bank)?;
        Self::resume_compact_host_from_profiles(start,path,address,scope,profiles,expected_world,minimum_source,witness)
    }
    /// No earlier V15/V16/V7 checkpoint is accepted here: the actual
    /// independently frozen new profile selects the distinct V17 envelope.
    pub(crate) fn resume_selected_compact_hd_combined_host_scoped(start:&SessionStart<'_>,path:&Path,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,
        tracks:&VerifiedRobotTrackSource,expected_world:Option<WorldIdentity>,minimum_source:u64,witness:&impl ExtendedSceneWitness)
        ->Result<PreparedExtendedSession,String>{
        let profiles=load_hd_combined_network_profiles(start,selection,plan,bank,fleet_bank,tracks)?;
        Self::resume_compact_host_from_profiles(start,path,address,scope,profiles,expected_world,minimum_source,witness)
    }
    /// Exact separately selected generator-inclusive V19 private Host
    /// save only. Distinct envelope and source/root witness before socket.
    pub(crate) fn resume_selected_compact_hd_combined_generator_host_scoped(start:&SessionStart<'_>,path:&Path,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,
        tracks:&VerifiedRobotTrackSource,expected_world:Option<WorldIdentity>,minimum_source:u64,witness:&impl ExtendedSceneWitness,
        expected:FrozenGasGeneratorTerms)->Result<PreparedExtendedSession,String>{
        let profiles=load_hd_combined_generator_network_profiles(start,selection,plan,bank,fleet_bank,tracks,expected)?;
        Self::resume_compact_host_from_profiles(start,path,address,scope,profiles,expected_world,minimum_source,witness)
    }
    pub(crate) fn resume_selected_compact_hd_combined_local_split_host(start:&SessionStart<'_>,path:&Path,
        selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,
        tracks:&VerifiedRobotTrackSource,expected_world:Option<WorldIdentity>,minimum_source:u64,witness:&impl ExtendedSceneWitness,
        expected:FrozenGasGeneratorTerms)->Result<PreparedExtendedSession,String>{
        let mut profiles=load_hd_combined_generator_network_profiles(start,selection,plan,bank,fleet_bank,tracks,expected)?;
        profiles.local_split=true;let ctx=context(start);
        let(world,loaded)=global_extended_checkpoint::load_selected_compact_extended_host_checkpoint(path,&ctx,&profiles,
            expected_world,minimum_source,COMPACT_EXTENDED_FROST_LIMITS,MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES,witness)?;
        let identity=global_extended_checkpoint::validated_compact_extended_network_identity(&ctx,&loaded.core.economy,&profiles)?;
        let CompactExtendedLoaded{core,ledger,industry,research,garage,stats,time,jetpack}=loaded;
        let mut bridge=GlobalSessionBridge::resume_compact_extended_local_split(start,identity,world,core,time)?;
        let owner=Self::from_restored(&mut bridge,profiles,world,ledger,industry,research,stats,jetpack)?;
        Ok(PreparedExtendedSession{bridge,owner,saved_garage:garage})
    }
    pub(crate) fn resume_selected_paged_hd_combined_generator_host_scoped(start:&SessionStart<'_>,path:&Path,address:SocketAddrV4,scope:TransportScope,
        selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,
        tracks:&VerifiedRobotTrackSource,expected_world:Option<WorldIdentity>,minimum_source:u64,witness:&impl ExtendedSceneWitness,
        expected:FrozenGasGeneratorTerms)->Result<PreparedExtendedSession,String>{
        let mut profiles=load_hd_combined_generator_network_profiles(start,selection,plan,bank,fleet_bank,tracks,expected)?;
        profiles.paged_ground=true;
        Self::resume_compact_host_from_profiles(start,path,address,scope,profiles,expected_world,minimum_source,witness)
    }
    pub(crate) fn resume_selected_paged_hd_combined_local_split_host(start:&SessionStart<'_>,path:&Path,
        selection:ExtendedSelection,plan:&NormalHomebasePlan,bank:&VerifiedOwnerTreeBank,fleet_bank:&VerifiedHdFleetModelBank,
        tracks:&VerifiedRobotTrackSource,expected_world:Option<WorldIdentity>,minimum_source:u64,witness:&impl ExtendedSceneWitness,
        expected:FrozenGasGeneratorTerms)->Result<PreparedExtendedSession,String>{
        let mut profiles=load_hd_combined_generator_network_profiles(start,selection,plan,bank,fleet_bank,tracks,expected)?;
        profiles.local_split=true;profiles.paged_ground=true;let ctx=context(start);
        let(world,loaded)=global_extended_checkpoint::load_selected_paged_compact_extended_checkpoint(path,&ctx,&profiles,
            PagedExtendedMode::LocalSplit,expected_world,minimum_source,witness)?;
        let identity=global_extended_checkpoint::validated_paged_compact_extended_identity(&ctx,&loaded.core.economy,&profiles,PagedExtendedMode::LocalSplit)?;
        let CompactExtendedLoaded{core,ledger,industry,research,garage,stats,time,jetpack}=loaded;
        let mut bridge=GlobalSessionBridge::resume_compact_extended_local_split(start,identity,world,core,time)?;
        let owner=Self::from_restored(&mut bridge,profiles,world,ledger,industry,research,stats,jetpack)?;
        Ok(PreparedExtendedSession{bridge,owner,saved_garage:garage})
    }
    fn resume_compact_host_from_profiles(start:&SessionStart<'_>,path:&Path,address:SocketAddrV4,scope:TransportScope,
        profiles:ExtendedProfiles,expected_world:Option<WorldIdentity>,minimum_source:u64,witness:&impl ExtendedSceneWitness)
        ->Result<PreparedExtendedSession,String>{
        let ctx=context(start);
        let(world,loaded)=if profiles.paged_ground{
            global_extended_checkpoint::load_selected_paged_compact_extended_checkpoint(path,&ctx,&profiles,PagedExtendedMode::Host,expected_world,minimum_source,witness)?
        }else{global_extended_checkpoint::load_selected_compact_extended_host_checkpoint(path,&ctx,&profiles,
            expected_world,minimum_source,COMPACT_EXTENDED_FROST_LIMITS,MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES,witness)?};
        let identity=if profiles.paged_ground{global_extended_checkpoint::validated_paged_compact_extended_identity(&ctx,&loaded.core.economy,&profiles,PagedExtendedMode::Host)?}
            else{global_extended_checkpoint::validated_compact_extended_network_identity(&ctx,&loaded.core.economy,&profiles)?};
        let CompactExtendedLoaded{core,ledger,industry,research,garage,stats,time,jetpack}=loaded;
        let mut bridge=GlobalSessionBridge::resume_compact_extended_host_scoped(start,address,scope,identity,world,core,time)?;
        if !bridge.compact_extended_network_selected()||bridge.industry_topology_selected()!=profiles.network_industry_topology_v15{
            return Err("actual restored compact extended Host immutable topology identity missing".into());}
        let owner=Self::from_restored(&mut bridge,profiles,world,ledger,industry,research,stats,jetpack)?;
        Ok(PreparedExtendedSession{bridge,owner,saved_garage:garage})
    }
    fn prepare_loaded_host(start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,profiles:ExtendedProfiles,
        world:WorldIdentity,loaded:ExtendedLoaded)->Result<PreparedExtendedSession,String> {
        let ctx=context(start);
        let identity=global_extended_checkpoint::validated_extended_identity(&ctx,&loaded.core.economy,&profiles)?;
        let ExtendedLoaded{core,ledger,industry,research,garage,stats,time,jetpack}=loaded;
        let mut bridge=GlobalSessionBridge::resume_extended_host_scoped(start,address,scope,identity,world,core,time)?;
        let owner=Self::from_restored(&mut bridge,profiles,world,ledger,industry,research,stats,jetpack)?;
        Ok(PreparedExtendedSession{bridge,owner,saved_garage:garage})
    }
    fn from_restored(bridge:&mut GlobalSessionBridge,profiles:ExtendedProfiles,world:WorldIdentity,ledger:SharedExternalLedger,
        industry:Option<IndustryState>,research:Option<GlobalResearch>,stats:Option<GlobalProgressStats>,jetpack:Option<JetpackReserveRecord>)->Result<Self,String> {
        let station_activation_pending=profiles.station.is_some();
        let mode=role(bridge)?;
        let combined=profiles.hd_combined_network_selected();
        if !matches_hd_combined_terms(&profiles,bridge)?||combined&&(mode!=AuthorityMode::NormalHost||!bridge.hd_network_quarantined()){
            return Err("foreign restored combined HD Host source/quarantine".into());
        }
        if bridge.industry_topology_selected()!=profiles.network_industry_topology_v15{return Err("restored immutable mandatory topology role mismatch".into());}
        if profiles.jetpack.is_some()&&mode!=AuthorityMode::NormalSolo&&!combined||ledger.jetpack_owned()!=jetpack.is_some(){
            return Err("restored selected Solo Jetpack role/paid reserve mismatch".into());
        }
        let jetpack=match (profiles.jetpack.as_ref(),jetpack){
            (Some(p),Some(record))=>Some(ConfirmedJetpackReserve::from_confirmed_record(p,record).map_err(str::to_string)?),
            (_,None)=>None,(None,Some(_))=>return Err("restored reserve without selected Jetpack".into()),
        };
        let state=Self{profiles,world,forest:bridge.profile().identity().clone(),mode,
            compact_storage:bridge.compact_extended_selected(),ledger,
            industry,research,stats,receipts:ProgressBatch::default(),fault:None,station_activation_pending,jetpack,host_industry_topology_offer:None,host_hd_combined_topology_offer:None};
        state.bind_research_consumers(bridge)?;state.check_bridge_binding(bridge)?;Ok(state)
    }
    pub(crate) fn world_identity(&self)->WorldIdentity{self.world}
    pub(crate) fn fleet_profile(&self)->Option<&FleetProfiles>{self.profiles.fleet.as_ref()}
    pub(crate) fn industry(&self)->Option<&IndustryState>{self.industry.as_ref()}
    pub(crate) fn robot_power_enabled(&self)->bool{self.profiles.industry.as_ref().is_some_and(IndustrySettings::robot_power_enabled)}
    pub(crate) fn storage_power_enabled(&self)->bool{self.profiles.storage_power}
    pub(crate) fn combined_station_industry_enabled(&self)->bool{
        self.profiles.station.is_some()&&self.profiles.industry.is_some()&&self.profiles.storage_power
    }
    pub(crate) fn hd_combined_generator_network_selected(&self)->bool{self.profiles.hd_combined_generator_network_selected()}
    pub(crate) fn compact_storage_enabled(&self)->bool{self.compact_storage}
    pub(crate) fn jetpack_selected(&self)->bool{self.profiles.jetpack.is_some()}
    pub(crate) fn jetpack_owned(&self)->bool{self.jetpack.is_some()&&self.ledger.jetpack_owned()}
    pub(crate) fn jetpack_profile(&self)->Option<&FrozenJetpackProfile>{self.profiles.jetpack.as_ref()}
    pub(crate) fn jetpack_record(&self)->Option<JetpackReserveRecord>{self.jetpack.as_ref().map(ConfirmedJetpackReserve::record)}
    pub(crate) fn jetpack_thrust(&self)->Option<f32>{self.jetpack.as_ref().map(ConfirmedJetpackReserve::thrust)}
    pub(crate) fn jetpack_reserve_fraction(&self)->Option<f64>{Some(self.jetpack.as_ref()?.reserve_fraction(self.profiles.jetpack.as_ref()?))}
    pub(crate) fn stop_jetpack(&mut self){if let Some(pack)=self.jetpack.as_mut(){pack.stop();}}
    /// Actual selected Solo scope for the existing runtime. The native
    /// caller must provide only current accepted controls and held-input
    /// lease. Unknown scene, menu, seat or binding revokes the ephemeral
    /// pack step without refilling its paid reserve.
    pub(crate) fn jetpack_step<'a>(&'a mut self,bridge:&GlobalSessionBridge,controls_ready:bool,held:bool)->Result<Option<JetpackStep<'a>>,String>{
        if let Err(e)=self.check_bridge(bridge){self.stop_jetpack();return Err(e);}
        let combined_host=self.mode==AuthorityMode::NormalHost&&self.profiles.hd_combined_network_selected()&&bridge.hd_combined_host_jetpack_selected();
        if !(self.mode==AuthorityMode::NormalSolo||combined_host)||!controls_ready||bridge.station_solo_pending()||bridge.station_solo_seated()||bridge.hd_network_quarantined(){
            self.stop_jetpack();return Ok(None);
        }
        if self.profiles.jetpack.is_none(){return Ok(None);}
        if !(bridge.jetpack_solo_selected()||combined_host)||bridge.extended_active_frame().is_some(){
            self.stop_jetpack();return Err("Jetpack lease requires current selected closed local authority frontier".into());
        }
        let Some(time)=bridge.confirmed_world_time()else{self.stop_jetpack();return Err("actual Jetpack lease time missing".into());};
        let profile=self.profiles.jetpack.as_ref().ok_or("actual selected Jetpack terms unavailable")?;
        profile.validate(bridge.runtime().settings()).map_err(str::to_string)?;
        let Some(reserve)=self.jetpack.as_mut()else{return Ok(None);};
        Ok(Some(JetpackStep::from_confirmed_owner(profile,reserve,held)
            .bind_authority(self.world.epoch,self.world.profile,time.confirmed_frame)))
    }
    /// Read back actual selected immutable bytes, never copy a caller's
    /// placement into a previously created authority. The native presenter
    /// must bind its one visible root against these exact read-only terms.
    pub(crate) fn normal_homebase_selection(&self)->Option<&[u8]>{
        self.profiles.normal_scene.as_ref().map(FrozenNormalSceneTerms::homebase_selection)
    }
    pub(crate) fn normal_tree_profile_tag(&self)->Option<u64>{
        self.profiles.normal_scene.as_ref().map(FrozenNormalSceneTerms::tree_profile_tag)
    }
    pub(crate) fn robot_track_profile(&self)->Option<&FrozenRobotTrackProfile>{self.profiles.robot_track_profile()}
    pub(crate) fn generator_terms(&self)->Option<FrozenGasGeneratorTerms>{self.profiles.generator_terms()}

    pub(crate) fn hd_network_scene_selection(&self)->Option<(&[u8],u64)>{
        self.profiles.network_hd_scene.as_ref().map(|s|(s.homebase_selection(),s.tree_profile_tag()))
    }
    pub(crate) fn paged_ground_enabled(&self)->bool{self.profiles.paged_ground}
    pub(crate) fn paid_fleet_machine_factors(&self)->Result<FleetResearchFactors,String>{global_extended_checkpoint::paid_fleet_factors_for_profiles(&self.profiles,self.research.as_ref())}
    pub(crate) fn paged_robot_research_enabled(&self)->bool{self.profiles.paged_robot_research_selected()}
    pub(crate) fn product_profile_switches(&self)->(bool,bool,bool){(self.profiles.research.is_some(),self.profiles.progress_stats,self.profiles.world_time)}
    pub(crate) fn research(&self)->Option<&GlobalResearch>{self.research.as_ref()}
    pub(crate) fn research_effects(&self)->Option<ResearchEffects>{self.research.as_ref().map(GlobalResearch::effects)}
    /// Same frozen terms as actual per-building solar generation. Native
    /// sky samples these exact terms and the same confirmed phase_tick.
    pub(crate) fn industry_daylight_terms(&self)->Option<(f64,f64,f64)>{
        self.profiles.industry_environment.as_ref().map(FrozenIndustryEnvironment::daylight_terms)
    }
    /// Read-only hidden gas-site hint. Real matching catalogue and actor
    /// position are checked by the native scanner; this changes no reveal.
    pub(crate) fn actual_gas_scanner_range(&self,bridge:&GlobalSessionBridge)->Result<f64,String>{
        self.check_bridge(bridge)?;
        self.profiles.industry_environment.as_ref().ok_or("actual gas scanner capability unavailable")?
            .effective_scanner_range(self.research_effects().map_or(1.0,|e|e.scanner_range),&self.forest)
    }
    /// A frozen rank quote is not proof its effect has a real native sink.
    /// Engineering consumes actual local Solo fleet terms, never dynamic
    /// V6 wire limits. Plasma requires the actual installed E266 route.
    pub(crate) fn research_consumer_issue(&self,track:ResearchTrack)->Option<&'static str>{
        if self.research.is_none(){return Some("Forschung nicht aktiviert");}
        match track {
            ResearchTrack::Thermodynamics=>None,
            ResearchTrack::Plasma if self.profiles.configured_heat=>None,
            ResearchTrack::Plasma=>Some("Konfigurierte Plasma-Werkzeuge nicht aktiviert"),
            ResearchTrack::Robotics if self.industry.is_some()&&(self.mode==AuthorityMode::NormalSolo||self.profiles.paged_robot_research_selected())=>None,
            ResearchTrack::Robotics=>Some("Tatsächlicher lokaler Solo-Roboterowner fehlt"),
            ResearchTrack::Geology if self.industry.is_some()&&self.profiles.industry_environment.is_some()=>None,
            ResearchTrack::Geology=>Some("Tatsächlicher Gas-Scanner nicht aktiviert"),
            ResearchTrack::Engineering if self.profiles.paged_robot_research_selected()=>None,
            ResearchTrack::Engineering if self.mode==AuthorityMode::NormalSolo&&self.profiles.fleet.is_some()=>None,
            ResearchTrack::Engineering=>Some("Maschinenforschung nur mit tatsächlicher Solo-Flotte"),
        }
    }
    fn bind_research_consumers(&self,bridge:&mut GlobalSessionBridge)->Result<(),String>{
        let Some(research)=self.research.as_ref() else{return Ok(());};
        for track in ResearchTrack::ALL {
            if research.rank(track)>0 {
                if let Some(reason)=self.research_consumer_issue(track){return Err(format!("paid rank has no actual consumer: {reason}"));}
            }
        }
        if let Some(industry)=self.industry.as_ref(){
            industry.validate_route_factor(research.effects().autonomous_route_efficiency)?;
            if self.profiles.paged_robot_research_selected(){industry.validate_robot_efficiency(research.effects().machine_drive_efficiency)?;}
        }
        if let Some(profile)=self.fleet_profile(){
            global_extended_checkpoint::paid_fleet_factors_for_profiles(&self.profiles,Some(research))?.validate(profile)?;
        }
        if let Some(profile)=self.profiles.industry_environment.as_ref(){
            profile.effective_scanner_range(research.effects().scanner_range,&self.forest)?;
        }
        let factors=global_extended_checkpoint::paid_research_heat_factors(Some(research))?;
        bridge.validate_extended_research_heat(self.world,factors)?;
        bridge.install_extended_research_heat(self.world,factors)
    }
    pub(crate) fn fault(&self)->Option<&str>{self.fault.as_deref()}
    fn check_bridge(&self,bridge:&GlobalSessionBridge)->Result<(),String>{
        if self.station_activation_pending{return Err("actual original station/Fleet+HD scene is quarantined pending current native proof".into());}
        if bridge.hd_network_quarantined(){return Err("actual original HD network scene is quarantined pending current native proof".into());}
        self.check_bridge_binding(bridge)
    }
    fn check_bridge_binding(&self,bridge:&GlobalSessionBridge)->Result<(),String>{
        let expected_heat=global_extended_checkpoint::paid_research_heat_factors(self.research.as_ref())?;
        let combined=self.profiles.hd_combined_network_selected();
        let combined_matches=match bridge.hd_combined_network_terms(){
            Some(terms)=>combined&&self.mode==AuthorityMode::NormalHost&&self.ledger.matches_hd_combined_source_terms(terms),
            None=>!combined,
        };
        // Exact immutable bytes were validated before the authority was
        // constructed. Recheck the selected domain on each owner access;
        // never infer generator capability from a live paid building.
        if !combined_matches||bridge.hd_combined_generator_network_terms().is_some()!=self.profiles.hd_combined_generator_network_selected()
            ||bridge.local_split_selected()!=self.profiles.local_split||bridge.paged_ground_selected()!=self.profiles.paged_ground{
            return Err("foreign actual combined HD owner identity/generator mode".into());
        }
        if self.fault.is_some()||self.industry.as_ref().is_some_and(IndustryState::faulted)
            ||self.research.as_ref().is_some_and(GlobalResearch::faulted)||bridge.fault().is_some()
            ||bridge.extended_world_identity()!=Some(self.world)||bridge.profile().identity()!=&self.forest
            ||bridge.compact_extended_selected()!=self.compact_storage
            ||bridge.jetpack_solo_selected()!=(self.profiles.jetpack.is_some()&&!combined)
            ||bridge.compact_extended_network_selected()!=(self.compact_storage&&self.mode==AuthorityMode::NormalHost)
            ||bridge.industry_topology_selected()!=self.profiles.network_industry_topology_v15
            ||bridge.hd_network_scene_selection().map(|(_,plan,tag)|(plan,tag))!=self.hd_network_scene_selection()
            ||self.hd_network_scene_selection().is_some()&&(self.mode!=AuthorityMode::NormalHost||!self.compact_storage)
            ||role(bridge)?!=self.mode||self.profiles.storage_power!=self.industry.as_ref().and_then(IndustryState::storage_power_evidence).is_some()
            ||!combined&&(self.profiles.storage_power||self.profiles.normal_scene.is_some()||self.profiles.jetpack.is_some())&&self.mode!=AuthorityMode::NormalSolo
            ||self.ledger.jetpack_owned()!=self.jetpack.is_some()||self.jetpack.is_some()&&self.profiles.jetpack.is_none()
            ||bridge.economy().is_none_or(|e|e.sandbox()
                ||e.compact_paid_area_bits().is_some()!=self.compact_storage
                ||e.configured_heat_enabled()!=self.profiles.configured_heat||e.research_heat_factors()!=expected_heat)
            ||bridge.surface().is_none_or(|f|f.is_compact()!=self.compact_storage||f.face_resolution()!=bridge.profile().face_resolution()
                ||f.radius_m().to_bits()!=self.forest.radius_m.to_bits()) {
            return Err("foreign or faulted native extended owner".into());
        }
        Ok(())
    }
    /// This actual selected Host owner separately confirms that the opaque
    /// native activation witness belongs to its one current authoritative
    /// economy/Frost/time/ledger. Guest never owns this adjunct.
    pub(crate) fn check_hd_network_activation(&self,bridge:&GlobalSessionBridge,proof:&impl HdNetworkActivationWitness)->Result<(),String>{
        self.check_bridge_binding(bridge)?;
        if self.mode!=AuthorityMode::NormalHost||self.hd_network_scene_selection().is_none()
            ||!bridge.hd_network_quarantined()||!bridge.matches_hd_network_activation(proof)
            ||self.station_activation_pending||self.industry.is_some()||self.fleet_profile().is_some(){
            return Err("foreign actual selected HD network Host activation owner".into());}
        Ok(())
    }
    /// Only the actual one quarantined V17 Host may consume its local
    /// original source/foot/spawn and expanded stationary support proof.
    /// No peer ticket or second clock is opened until both owner and bridge
    /// have passed their real release. Dynamic robot admission is separate.
    pub(crate) fn release_hd_combined_host_activation(&mut self,bridge:&mut GlobalSessionBridge,controls:&mut GlobalSessionControls,
        proof:&impl HdCombinedActivationWitness,station:&crate::native_station::CombinedStationPhysicalRead,native:&impl HdCombinedNativeSceneWitness,
        terrain:&Arc<crate::terrain::ForestTerrain>,layout:&Arc<ForestLayout>,support:&crate::preview_world_support::WorldSupport,
        plan:&NormalHomebasePlan)->Result<(),String>{
        self.check_bridge_binding(bridge)?;
        if !self.profiles.hd_combined_network_selected()||self.mode!=AuthorityMode::NormalHost||!self.station_activation_pending
            ||!bridge.matches_hd_combined_activation(proof)||!station.matches_host_pending(bridge,self)
            ||proof.hd_combined_station_terms()!=station.terms()||proof.hd_combined_paid_wings()!=station.stage().paid_wings().len()
            ||self.industry.is_none()||!native.matches_host_pending(bridge,self,station)
            ||!native.matches_host_pending_dynamic(bridge,self,station){return Err("actual V17 native combined Host scene/owner proof incomplete".into());}
        controls.bind_hd_combined_peer_support(bridge,proof,terrain,layout,support,plan)?;
        controls.release_hd_combined_activation(bridge,proof)?;
        self.station_activation_pending=false;Ok(())
    }
    pub(crate) fn station_selection(&self)->Option<&FrozenStationSelection>{self.profiles.station.as_ref()}
    pub(crate) fn station_fleet_model_tag(&self)->Option<u64>{self.station_selection().map(FrozenStationSelection::fleet_model_tag)}
    pub(crate) fn station_fleet_model_terms(&self)->Option<&[u8]>{self.station_selection().map(FrozenStationSelection::fleet_model_terms)}
    pub(crate) fn station_activation_pending(&self)->bool{self.station_activation_pending}
    /// Final one-time release of the actual already installed quarantined
    /// pair. The native proof constructor remains sealed until real current
    /// original Base/paid roots, physical Support, Fleet original model
    /// bank and HD stationary collision are all certified together.
    pub(crate) fn release_station_activation(&mut self,bridge:&mut GlobalSessionBridge,fleet:&Fleet,asset_root:&Path,
        bank:&VerifiedHdFleetModelBank,guard:StationActivationGuard,proof:StationActivationProof)->Result<(),String>{
        if !proof.matches(&guard)||!guard.matches_current(self,bridge,fleet,asset_root,bank){
            return Err("foreign/stale or mutated actual quarantined station activation".into());
        }
        // Explicit new stationary Solo seat capability only, after real
        // selected profile and final proof, before any accepted gameplay.
        bridge.enable_station_solo_seat(self.world)?;
        self.station_activation_pending=false;Ok(())
    }
    pub(crate) fn station_read<'a>(&'a self,bridge:&GlobalSessionBridge)->Result<StationOwnerRead<'a,'a>,String>{
        self.station_read_for_publication(bridge,None)
    }
    pub(crate) fn station_read_for_publication<'a,'p>(&'a self,bridge:&GlobalSessionBridge,publication:Option<&'a PreparedStationPublication<'p>>)
        ->Result<StationOwnerRead<'a,'p>,String>{
        // The quarantined actual owner may be read to stage paid originals.
        // It must never admit a purchase/publication or accept an active
        // gameplay frame until the final actual native activation proof.
        self.check_bridge_binding(bridge)?;
        if self.station_activation_pending&&(publication.is_some()||bridge.extended_active_frame().is_some()
            ||bridge.station_solo_world().is_some()&&!bridge.station_solo_pending()){
            return Err("quarantined actual station owner is read-only for staging".into());
        }
        // V17 owner can continue reading its exact already paid stage in
        // current live active/closed frames for physical support maintenance
        // and checkpoint proof. Publication/purchase remains separate, never
        // inferred from a live station read or a connected Guest offer.
        let combined_read_only=self.profiles.hd_combined_network_selected()&&self.mode==AuthorityMode::NormalHost
            &&self.station_activation_pending==bridge.hd_network_quarantined()&&publication.is_none()
            &&(!self.station_activation_pending||bridge.extended_active_frame().is_none());
        let combined_publication=self.profiles.hd_combined_network_selected()&&self.mode==AuthorityMode::NormalHost
            &&!self.station_activation_pending&&!bridge.hd_network_quarantined()&&publication.is_some()&&bridge.extended_active_frame().is_some()
            &&bridge.host_industry_topology_binding().is_none()&&!bridge.host_industry_topology_locked()&&bridge.hd_combined_station_rebind_pending().is_none();
        if self.mode!=AuthorityMode::NormalSolo&&!combined_read_only&&!combined_publication{
            return Err("actual Station requires local Solo or current selected no-peer Host publication".into());}
        let selection=self.station_selection().ok_or("explicit actual station capability unavailable")?;
        let research=self.research.as_ref().ok_or("actual station research unavailable")?;
        let source=bridge.source_sequence().ok_or("missing actual station source")?;
        let clock=bridge.confirmed_world_time().ok_or("actual station needs confirmed authority time")?;
        let stage=self.ledger.station_stage(selection,research,source,clock.confirmed_frame)?;
        let frame=bridge.extended_active_frame().map_or(0,|f|f.frame);
        if frame!=0&&frame!=clock.confirmed_frame{return Err("mixed station authority frame".into());}
        let balance=bridge.economy().ok_or("actual station wallet unavailable")?.balance();
        Ok(StationOwnerRead{world:self.world,lifetime:self.ledger.authority_lifetime(),selection,stage,
            source,frame,rank:research.rank(ResearchTrack::Engineering),balance,publication})
    }
    /// Canonical paid station transaction. As long as native source is only
    /// inspected (no paid original physical support prepared), there is no
    /// PreparedStationPublication to pass: UI remains explicitly disabled.
    /// Confirm the actual same-frame intent before allocating its unique
    /// shared order, debit the existing bridge wallet exactly once, then
    /// release the already-prepared infallible native publication. A declined
    /// wallet command consumes its admitted serial but creates no paid row.
    pub(crate) fn purchase_local_station(&mut self,bridge:&mut GlobalSessionBridge,intent:StationPurchaseIntent,
        publication:PreparedStationPublication<'_>)->Result<StationPurchaseReceipt,String>{
        if bridge.host_industry_topology_locked(){return Err("paid station topology frozen while authenticated peer connected".into());}
        let (terms,source,frame)={
            let read=self.station_read_for_publication(bridge,Some(&publication))?;
            if !publication.matches(read.selection,publication.target(),&read){return Err("foreign prepared station publication".into());}
            let terms=intent.confirm(read.selection,&read)?;
            if terms.target()!=publication.target(){return Err("prepared publication differs from actual station intent".into());}
            (terms,read.source,read.frame)
        };
        let mut admission=Some(self.ledger.admit_station(&terms)?);
        let selection=self.profiles.station.as_ref().expect("validated selected station");
        let research=self.research.as_ref().expect("validated actual station research");
        let result=bridge.with_extended_wallet(self.world,|wallet|self.ledger.debit_station(wallet,terms,
            admission.take().expect("single actual station admission"),selection,research,source,frame));
        if let Some(token)=admission.take(){self.ledger.cancel_local(token)?;}
        let receipt=result?;
        publication.publish(receipt);
        if self.profiles.hd_combined_network_selected(){bridge.require_hd_combined_station_rebind(receipt.target().paid_wings().len());}
        Ok(receipt)
    }
    /// Native calls after the actual published paid original stage is fully
    /// propagated. Holds the owner at the same closed frame until the same
    /// canonical peer structure union mirrors the real paid support.
    pub(crate) fn refresh_hd_combined_station_support(&self,bridge:&mut GlobalSessionBridge,controls:&mut GlobalSessionControls,
        station:&crate::native_station::CombinedStationPhysicalRead,plan:&NormalHomebasePlan,support:&crate::preview_world_support::WorldSupport)->Result<bool,String>{
        let Some(wings)=bridge.hd_combined_station_rebind_pending()else{return Ok(false);};
        self.check_bridge(bridge)?;
        if !self.profiles.hd_combined_network_selected()||!station.matches_host_live(bridge,self)||station.stage().paid_wings().len()!=wings
            ||!self.station_selection().is_some_and(|s|s.matches_plan(plan)&&s.frozen_bytes()==station.terms()){
            return Err("actual paid original Station physical mirror proof missing".into());}
        controls.refresh_hd_combined_station_support(bridge,plan,support,wings)?;Ok(true)
    }
    /// Capture one single authoritative frame and pass its validated bound
    /// checkpoint to the requested synchronous native publication operation.
    fn with_capture<T>(&self,bridge:&GlobalSessionBridge,layout:&ForestLayout,fleet:Option<&Fleet>,
        witness:&impl ExtendedSceneWitness,f:impl FnOnce(&CheckpointContext<'_>,CapturedExtended<'_>)->Result<T,String>)->Result<T,String> {
        self.check_bridge(bridge)?;
        if bridge.extended_active_frame().is_some()||!self.receipts.rows.is_empty(){return Err("finish actual extended frame before checkpoint".into());}
        if fleet.is_some_and(Fleet::seated){return Err("land and dismount the actual fleet before checkpoint".into());}
        let garage=match (self.fleet_profile(),fleet) {
            (None,None)=>None,
            (Some(p),Some(actual))=>{
                let proof=actual.garage_ledger()?;
                let machine=global_extended_checkpoint::paid_fleet_factors_for_profiles(&self.profiles,self.research.as_ref())?;
                if !proof.matches_researched_profile(p,machine)||actual.research_machine_factors()!=machine{
                    return Err("actual fleet profile or paid Engineering mismatch".into());
                }Some(proof)
            }
            _=>return Err("actual fleet/capability mismatch".into()),
        };
        bridge.with_extended_capture(layout,|ctx,frost,economy,story,replica,marks,world,time|{
            let clock=FrameClock{tick:time.map_or(0,|t|t.snapshot().confirmed_frame),elapsed_s:0.0};
            let view=PassiveOwner{world,forest:&self.forest,profile:ctx.profile,mode:self.mode,frontier:story.last_source_sequence(),
                frost,economy,ledger:&self.ledger,clock,receipts:&[]};
            let parts=ExtendedCapture{ledger:&self.ledger,industry:self.industry.as_ref(),
                research:self.research.as_ref(),garage:garage.as_ref(),stats:self.stats.as_ref(),time,jetpack:self.jetpack_record()};
            let cp=match (replica,self.compact_storage,self.mode){
                (ExtendedReplicaCapture::Solo,true,AuthorityMode::NormalSolo) if self.profiles.paged_ground=>
                    CapturedExtended::Compact(global_extended_checkpoint::capture_paged_compact_extended_checkpoint(ctx,&self.profiles,&view,
                        frost,economy,story,marks,parts,witness,PagedExtendedMode::Solo)?),
                (ExtendedReplicaCapture::CompactHost(host),true,AuthorityMode::NormalHost) if self.profiles.paged_ground=>
                    CapturedExtended::CompactHost(global_extended_checkpoint::capture_paged_compact_extended_host_checkpoint(ctx,&self.profiles,&view,
                        frost,economy,story,host,marks,parts,witness,
                        if self.profiles.local_split{PagedExtendedMode::LocalSplit}else{PagedExtendedMode::Host})?),
                (ExtendedReplicaCapture::Solo,true,AuthorityMode::NormalSolo)=>
                    CapturedExtended::Compact(global_extended_checkpoint::capture_compact_extended_checkpoint(ctx,&self.profiles,&view,
                        frost,economy,story,marks,parts,witness)?),
                (ExtendedReplicaCapture::CompactHost(host),true,AuthorityMode::NormalHost)=>
                    CapturedExtended::CompactHost(global_extended_checkpoint::capture_compact_extended_host_checkpoint(ctx,&self.profiles,&view,
                        frost,economy,story,host,marks,parts,witness)?),
                (ExtendedReplicaCapture::Solo,false,AuthorityMode::NormalSolo)=>
                    CapturedExtended::Legacy(global_extended_checkpoint::capture_extended_checkpoint(ctx,&self.profiles,&view,
                        frost,economy,story,None,marks,parts,witness)?),
                (ExtendedReplicaCapture::LegacyHost(replica),false,AuthorityMode::NormalHost)=>
                    CapturedExtended::Legacy(global_extended_checkpoint::capture_extended_checkpoint(ctx,&self.profiles,&view,
                        frost,economy,story,Some(replica),marks,parts,witness)?),
                _=>return Err("foreign actual extended checkpoint storage/role witness".into()),
            };
            f(ctx,cp)
        })
    }
    pub(crate) fn capture(&self,bridge:&GlobalSessionBridge,layout:&ForestLayout,fleet:Option<&Fleet>,
        witness:&impl ExtendedSceneWitness)->Result<ExtendedCheckpoint,String> {
        if self.compact_storage{return Err("explicit compact extended owner cannot produce a legacy leaf checkpoint".into());}
        self.with_capture(bridge,layout,fleet,witness,|_,cp|match cp{
            CapturedExtended::Legacy(cp)=>Ok(cp),
            CapturedExtended::Compact(_)|CapturedExtended::CompactHost(_)=>Err("explicit compact extended owner requires compact publication".into()),
        })
    }
    pub(crate) fn save(&self,bridge:&GlobalSessionBridge,layout:&ForestLayout,fleet:Option<&Fleet>,path:&Path,
        witness:&impl ExtendedSceneWitness)->Result<(),String> {
        self.with_capture(bridge,layout,fleet,witness,|ctx,cp|match cp{
            CapturedExtended::Legacy(cp)=>global_extended_checkpoint::write_extended_checkpoint(path,ctx,&self.profiles,&cp,witness),
            CapturedExtended::Compact(cp)|CapturedExtended::CompactHost(cp) if cp.paged_mode().is_some()=>
                global_extended_checkpoint::write_paged_compact_extended_checkpoint(path,ctx,&self.profiles,&cp,cp.paged_mode().expect("checked paged mode"),witness,true),
            CapturedExtended::Compact(cp)=>global_extended_checkpoint::write_compact_extended_checkpoint(path,ctx,&self.profiles,&cp,
                COMPACT_EXTENDED_FROST_LIMITS,MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES,witness),
            CapturedExtended::CompactHost(cp)=>global_extended_checkpoint::write_compact_extended_host_checkpoint(path,ctx,&self.profiles,&cp,
                COMPACT_EXTENDED_FROST_LIMITS,MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES,witness),
        })
    }
    pub(crate) fn save_new(&self,bridge:&GlobalSessionBridge,layout:&ForestLayout,fleet:Option<&Fleet>,path:&Path,
        witness:&impl ExtendedSceneWitness)->Result<(),String> {
        self.with_capture(bridge,layout,fleet,witness,|ctx,cp|match cp{
            CapturedExtended::Legacy(cp)=>global_extended_checkpoint::write_extended_checkpoint_new(path,ctx,&self.profiles,&cp,witness),
            CapturedExtended::Compact(cp)|CapturedExtended::CompactHost(cp) if cp.paged_mode().is_some()=>
                global_extended_checkpoint::write_paged_compact_extended_checkpoint(path,ctx,&self.profiles,&cp,cp.paged_mode().expect("checked paged mode"),witness,false),
            CapturedExtended::Compact(cp)=>global_extended_checkpoint::write_compact_extended_checkpoint_new(path,ctx,&self.profiles,&cp,
                COMPACT_EXTENDED_FROST_LIMITS,MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES,witness),
            CapturedExtended::CompactHost(cp)=>global_extended_checkpoint::write_compact_extended_host_checkpoint_new(path,ctx,&self.profiles,&cp,
                COMPACT_EXTENDED_FROST_LIMITS,MAX_COMPACT_EXTENDED_CHECKPOINT_BYTES,witness),
        })
    }
    /// Native Fleet invokes after actual local station/owner admission but
    /// before purchase validation. A declined request still consumes ID.
    pub(crate) fn begin_local_garage_purchase(&mut self,bridge:&GlobalSessionBridge,tier:usize)->Result<LocalExternalAdmission,String> {
        self.check_bridge(bridge)?;self.ledger.admit_vehicle(self.world,tier)
    }
    pub(crate) fn finish_local_garage_purchase(&mut self,admission:LocalExternalAdmission)->Result<(),String> {
        self.ledger.cancel_local(admission)
    }
    /// Real checked GarageSpend callback; the actual Fleet updates Garage
    /// after this succeeds, never replays the payment on the other side.
    pub(crate) fn debit_local_garage(&mut self,bridge:&mut GlobalSessionBridge,profiles:&FleetProfiles,
        before:&Garage,offer:GarageSpend,frame:Option<ConfirmedWorldFrame>,admission:Option<LocalExternalAdmission>)->Result<(),String> {
        if let Err(e)=self.check_bridge(bridge) {
            if let Some(token)=admission {self.ledger.cancel_local(token)?;}return Err(e);
        }
        let key=match (offer.kind(),admission) {
            (GarageSpendKind::Purchase,Some(token))=>GarageDebitKey::Purchase(token),
            (GarageSpendKind::Charge{..},None)=>{
                if self.fleet_profile().is_some_and(FleetProfiles::energy_free_players){return Err("E288 player vehicles have no charging".into());}
                let actual=bridge.extended_active_frame().filter(|f|f.simulated_dt_s>0.0)
                    .ok_or("charge requires actual positive confirmed owner frame")?;
                if frame!=Some(actual){return Err("foreign vehicle charge frame".into());}
                GarageDebitKey::Charge{confirmed_frame:actual.frame}
            }
            (_,Some(token))=>{self.ledger.cancel_local(token)?;return Err("vehicle purchase token applied to charge".into());}
            _=>return Err("vehicle checkout missing admitted local order".into()),
        };
        let world=self.world;let mut key=Some(key);
        let machine=global_extended_checkpoint::paid_fleet_factors_for_profiles(&self.profiles,self.research.as_ref());
        let storage=self.industry.as_ref().and_then(IndustryState::storage_power_evidence);
        let ledger=&mut self.ledger;
        let result=machine.and_then(|machine|bridge.with_extended_wallet(world,|wallet|
            ledger.debit_garage(world,wallet,profiles,before,offer,key.take().expect("one actual garage checkout"),machine,storage)));
        // If the actual bridge rejected before entering callback, close
        // the still-held admission without minting money or reusing its ID.
        if let Some(GarageDebitKey::Purchase(token))=key {self.ledger.cancel_local(token)?;}
        result
    }
    /// Real local native purchase only, after the current actual shop/scene
    /// witness has been checked by the existing UI owner. No numeric price
    /// or raw reserve supplied by that caller. Real shared checkpoint ledger
    /// and one actual wallet; denied orders never create ownership.
    pub(crate) fn purchase_local_jetpack(&mut self,bridge:&mut GlobalSessionBridge,access:&impl NativeJetpackAccess)->Result<(),String>{
        self.check_bridge(bridge)?;
        let combined_host=self.mode==AuthorityMode::NormalHost&&self.profiles.hd_combined_network_selected()&&bridge.hd_combined_host_jetpack_selected();
        if !(self.mode==AuthorityMode::NormalSolo||combined_host)||bridge.station_solo_seated()||bridge.hd_network_quarantined()||!access.local_jetpack_access(bridge){
            return Err("actual local Jetpack shop access denied".into());
        }
        let profile=self.profiles.jetpack.ok_or("actual selected Jetpack unavailable")?;
        profile.validate(bridge.runtime().settings()).map_err(str::to_string)?;
        if self.jetpack_owned(){return Err("Jetpack already purchased".into());}
        let prerequisite=global_extended_checkpoint::jetpack_prerequisite(bridge.economy().ok_or("actual Jetpack wallet unavailable")?)
            .ok_or("first acquire a real tool other than Atem")?;
        let source=bridge.source_sequence().ok_or("actual Jetpack source missing")?;
        let time=bridge.confirmed_world_time().ok_or("actual Jetpack confirmed time missing")?;
        // If a real owner frame is open, use it; otherwise the existing
        // wallet commit confirms exactly one zero-dt serial. Exclusive borrow
        // means it cannot change between preflight and the actual confirmation.
        let frame=match bridge.extended_active_frame(){Some(f) if f.frame==time.confirmed_frame=>f.frame,
            Some(_)=>return Err("mixed actual Jetpack purchase frame".into()),
            None=>time.confirmed_frame.checked_add(1).ok_or("Jetpack authority frame exhausted")?};
        let world=self.world;let mut pending=Some(self.ledger.admit_jetpack(world,prerequisite,source,frame)?);
        let ledger=&mut self.ledger;
        let result=bridge.with_extended_wallet(world,|wallet|ledger.debit_jetpack(wallet,pending.take().expect("one actual Jetpack admission"),&profile,source,frame));
        if let Some(token)=pending{self.ledger.cancel_local(token)?;}
        let receipt=result?;
        let (actual_world,_order,actual_source,actual_frame,record)=receipt.consume();
        if actual_world!=world||actual_source!=source||actual_frame!=frame
            ||bridge.extended_active_frame().is_none_or(|f|f.frame!=actual_frame)||bridge.source_sequence()!=Some(actual_source){
            self.fault=Some("actual paid Jetpack receipt/frame mismatch".into());return Err("actual paid Jetpack receipt/frame mismatch".into());
        }
        // Install full reserve once only after the actual typed debit, never
        // on restore/rejoin/retry. All validation was preflighted in ledger.
        self.jetpack=Some(ConfirmedJetpackReserve::from_confirmed_record(&profile,record).map_err(|e|{self.fault=Some(e.into());e.to_string()})?);
        Ok(())
    }
    pub(crate) fn research_quote(&self,bridge:&GlobalSessionBridge,node:ResearchNode)->Result<ResearchQuote,String> {
        self.check_bridge(bridge)?;
        self.research.as_ref().ok_or("research capability unavailable")?.quote(&self.read(bridge)?,node)
    }
    /// Actual native local station/UI authorization, not a guest packet.
    /// Accepted local command uses one serial even when rank is declined.
    pub(crate) fn purchase_local_rank(&mut self,bridge:&mut GlobalSessionBridge,node:ResearchNode,
        access:&impl NativeResearchAccess,mut fleet:Option<&mut Fleet>)->Result<ResearchReceipt,String>{
        self.check_bridge(bridge)?;
        if !access.local_rank_access(bridge,node){return Err("local research access denied".into());}
        if node.track==ResearchTrack::Geology&&!access.scanner_ready(bridge){
            return Err("actual matching gas catalogue unavailable".into());
        }
        if (node.track==ResearchTrack::Robotics||node.track==ResearchTrack::Engineering&&self.profiles.paged_robot_research_selected())
            &&!access.robot_support_ready(bridge,self.robot_track_profile()){
            return Err("actual native robot models/consumer unavailable".into());
        }
        if let Some(reason)=self.research_consumer_issue(node.track){return Err(reason.into());}
        let quote=self.research_quote(bridge,node)?;
        let admission=self.ledger.admit_research(self.world,node)?;let order=admission.order();
        // Preflight real effect representability/settled delayed queue before
        // the actual typed debit, not after money has changed. A denied
        // admitted command still closes its persistent request serial.
        let preflight=(||{
            if quote.status!=global_research::QuoteStatus::Ready{return Ok(());}
            let target=quote.target_factor.ok_or("actual next rank has no frozen effect factor")?;
            let current=global_extended_checkpoint::paid_research_heat_factors(self.research.as_ref())?;
            match node.track{
                ResearchTrack::Thermodynamics=>bridge.validate_extended_research_heat(self.world,ResearchHeatFactors::new(target,current.plasma())?),
                ResearchTrack::Plasma=>bridge.validate_extended_research_heat(self.world,ResearchHeatFactors::new(current.ordinary(),target)?),
                ResearchTrack::Robotics=>self.industry.as_ref().ok_or("actual robotics owner unavailable")?.validate_route_factor(target),
                ResearchTrack::Geology=>self.profiles.industry_environment.as_ref().ok_or("actual gas scanner unavailable")?
                    .effective_scanner_range(target,&self.forest).map(|_|()),
                ResearchTrack::Engineering if self.profiles.paged_robot_research_selected()=>
                    self.industry.as_ref().ok_or("actual powered Robotics owner unavailable")?.validate_robot_efficiency(target),
                ResearchTrack::Engineering=>{
                    let actual=fleet.as_deref().ok_or("actual Solo Fleet unavailable")?;
                    let profile=self.fleet_profile().ok_or("actual frozen fleet profile unavailable")?;
                    let current=global_extended_checkpoint::paid_fleet_factors_for_profiles(&self.profiles,self.research.as_ref())?;
                    if actual.research_machine_factors()!=current||!actual.garage_ledger()?.matches_researched_profile(profile,current){
                        return Err("actual Fleet differs from paid Engineering terms".into());
                    }
                    actual.validate_research_machine(FleetResearchFactors::new(target,target)?)
                }
            }
        })();
        if let Err(e)=preflight{self.ledger.cancel_local(admission)?;return Err(e);}
        let research=self.research.as_mut().expect("validated actual research");
        let mut view=ResearchLive{bridge,ledger:&mut self.ledger,world:self.world,forest:&self.forest,mode:self.mode,admission:Some(admission)};
        let result=research.purchase(&mut view,global_research::OrderId{player:order.player,seq:order.seq},node);
        if let Some(token)=view.admission.take(){view.ledger.cancel_local(token)?;}
        drop(view);
        if result.as_ref().is_ok_and(|r|r.status==global_research::PurchaseStatus::Purchased){
            let install=(||{
                self.bind_research_consumers(bridge)?;
                if node.track==ResearchTrack::Engineering&&!self.profiles.paged_robot_research_selected(){
                    let actual=fleet.as_deref_mut().ok_or("paid Engineering missing actual Fleet")?;
                    actual.install_research_machine(global_extended_checkpoint::paid_fleet_factors_for_profiles(&self.profiles,self.research.as_ref())?)?;
                }
                Ok::<(),String>(())
            })();
            if let Err(e)=install{self.fault=Some(format!("paid rank effect install failed: {e}"));return Err(e);}
        }
        result
    }
    fn read<'a>(&'a self,bridge:&'a GlobalSessionBridge)->Result<PassiveOwner<'a>,String> {
        Ok(PassiveOwner{world:self.world,forest:&self.forest,profile:bridge.profile(),mode:self.mode,
            frontier:bridge.source_sequence().ok_or("missing actual source")?,
            frost:bridge.surface().ok_or("missing actual frost")?,economy:bridge.economy().ok_or("missing actual wallet")?,
            ledger:&self.ledger,clock:FrameClock{tick:bridge.confirmed_world_time().map_or(0,|t|t.confirmed_frame),elapsed_s:0.0},receipts:&[]})
    }
    /// Actual selected compact-network Host after the existing whole-frame
    /// finalizer. No Guest owner/ledger, stale source, pending accepted
    /// work or storage transfer can yield an industry presentation view.
    pub(crate) fn enable_industry_topology_v15(&self,bridge:&mut GlobalSessionBridge)->Result<(),String>{
        self.check_bridge(bridge)?;
        if self.mode!=AuthorityMode::NormalHost||!bridge.compact_extended_network_selected()
            ||self.industry.is_none()||!self.profiles.world_time||!self.profiles.network_industry_topology_v15{
            return Err("V15 requires actual immutable selected compact Extended Host industry profile".into());
        }
        bridge.enable_industry_topology_v15()
    }
    /// Offer an exact closed actual owner read via reliable transport.
    /// The typed immutable full row set stays for subsequent equality check,
    /// not a stale optional V14 view nor a hash-only ACK.
    pub(crate) fn sync_industry_topology_offer(&mut self,bridge:&mut GlobalSessionBridge)->bool{
        if self.profiles.hd_combined_network_selected(){return self.sync_hd_combined_topology_offer(bridge);}
        if !bridge.host_industry_topology_locked(){self.host_industry_topology_offer=None;return false;}
        let Some(binding)=bridge.host_industry_topology_offer_needed()else{return false;};
        let result=(||->Result<bool,String>{
            let(terms,view)=self.confirmed_industry_view(bridge)?.ok_or("actual selected Host industry missing")?;
            let read=view.structural_read()?;
            let clock=bridge.confirmed_world_time().ok_or("actual closed Host topology clock unavailable")?;
            if binding.world!=read.world()||bridge.source_sequence()!=Some(read.source_sequence())
                ||clock.confirmed_frame!=read.confirmed_frame(){return Err("foreign current actual topology offer".into());}
            let sent=bridge.publish_host_industry_topology_offer(binding,read.source_sequence(),clock,read.immutable_stamp(),view.encode(&terms)?)?;
            if sent{self.host_industry_topology_offer=Some((binding,read));}Ok(sent)
        })();
        match result{
            Ok(sent)=>{if sent{bridge.note_industry_topology_wire_error(None);}sent}
            Err(error)=>{bridge.note_industry_topology_wire_error(Some(error));false}
        }
    }
    /// Actual one canonical owner, closed source/time, exact immutable
    /// selected Stage/industry and paid robot identity set. Dynamic tracks
    /// and body positions are explicitly NOT proven by this static read.
    fn confirmed_hd_combined_topology(&self,bridge:&GlobalSessionBridge)->Result<(IndustryViewTerms,IndustryView,HdCombinedStaticRead,WorldTimeSnapshot),String>{
        if !self.profiles.hd_combined_network_selected()||self.mode!=AuthorityMode::NormalHost{
            return Err("actual selected combined HD Host required".into());
        }
        let generator_selected=self.profiles.hd_combined_generator_network_selected();
        if self.industry.as_ref().is_none_or(|i|i.supply().generator_enabled()!=generator_selected
            ||i.generator_terms()!=self.generator_terms())||!matches_hd_combined_terms(&self.profiles,bridge)?{
            return Err("actual selected combined generator/industry source differs".into());
        }
        let(terms,view)=self.confirmed_industry_view(bridge)?.ok_or("actual combined industry view missing")?;
        let clock=bridge.confirmed_world_time().ok_or("actual combined clock missing")?;
        let selection=self.station_selection().ok_or("actual original combined station missing")?;
        let research=self.research.as_ref().ok_or("actual combined research missing")?;
        let(stage,paid)=self.ledger.station_topology_frontier(selection,research,view.source_sequence(),clock.confirmed_frame)?;
        let station=crate::transport::CombinedStationRead{
            terms_stamp:crate::transport::hd_combined_station_terms_stamp(selection.frozen_bytes()).map_err(|e|e.to_string())?,
            fleet_model_tag:selection.fleet_model_tag(),stage:match stage{
                StationStage::Base=>crate::transport::CombinedStationStage::Base,
                StationStage::Workshop=>crate::transport::CombinedStationStage::Workshop,
                StationStage::Hangar=>crate::transport::CombinedStationStage::Hangar,
            },paid:paid.map(|(source,frame)|crate::transport::CombinedStationPaidFrontier{source,frame}),
        };
        let read=HdCombinedStaticRead::from_view(station,&view,generator_selected)?;
        if bridge.source_sequence()!=Some(read.source)||clock.confirmed_frame!=read.frame||read.world!=self.world{
            return Err("actual combined closed Frost/time differs".into());
        }
        Ok((terms,view,read,clock))
    }
    pub(crate) fn sync_hd_combined_topology_offer(&mut self,bridge:&mut GlobalSessionBridge)->bool{
        if !bridge.host_industry_topology_locked(){self.host_hd_combined_topology_offer=None;return false;}
        let Some(binding)=bridge.host_hd_combined_topology_offer_needed()else{return false;};
        let result=(||->Result<bool,String>{
            let(terms,view,read,clock)=self.confirmed_hd_combined_topology(bridge)?;
            if binding.world!=read.world{return Err("foreign current combined guest binding".into());}
            let sent=bridge.publish_host_hd_combined_topology_offer(binding,read.source,clock,read.revision,read.stamp,read.station,view.encode(&terms)?)?;
            if sent{self.host_hd_combined_topology_offer=Some((binding,read));}Ok(sent)
        })();
        match result{Ok(sent)=>{if sent{bridge.note_industry_topology_wire_error(None);}sent},Err(e)=>{bridge.note_industry_topology_wire_error(Some(e));false}}
    }
    pub(crate) fn offered_hd_combined_topology(&self,bridge:&GlobalSessionBridge)->Option<(crate::transport::SessionBinding,&HdCombinedStaticRead)>{
        self.check_bridge(bridge).ok()?;let(b,read)=self.host_hd_combined_topology_offer.as_ref()?;
        let(binding,c)=bridge.offered_host_hd_combined_topology()?;
        (*b==binding&&read.matches_challenge(c)&&self.industry.as_ref()?.supply().confirmed_topology_revision()==read.revision).then_some((*b,read))
    }
    /// ACK alone yields a pending read for the actual native physical
    /// proof producer; exact current static rows must still match.
    pub(crate) fn pending_hd_combined_topology_native_request(&self,bridge:&GlobalSessionBridge)->Result<Option<HostHdCombinedTopologyRequest>,String>{
        let Some((binding,c))=bridge.host_hd_combined_native_request()else{return Ok(None);};
        let(b,offered)=self.offered_hd_combined_topology(bridge).ok_or("actual combined offer rows missing")?;
        let(_,view,current,clock)=self.confirmed_hd_combined_topology(bridge)?;
        if b!=binding||!offered.matches_challenge(c)||!offered.same_topology(&current)||current.source<c.source||current.frame<c.frame{
            return Err("actual combined paid topology differs from exact offered rows".into());
        }
        Ok(Some(HostHdCombinedTopologyRequest{binding,challenge:c,current,view,clock,lifetime:self.ledger.authority_lifetime().clone()}))
    }
    /// One actual closed Host dynamic source. Native supplies only its
    /// genuinely current original Robot pose/heading and pack source; every
    /// paid row and actual confirmed receipt is independently compared to
    /// the canonical typed owner read, never to a renderer-only estimate.
    pub(crate) fn publish_hd_combined_dynamic(&self,bridge:&mut GlobalSessionBridge,native:&impl HdCombinedNativeDynamicWitness)->Result<bool,String>{
        let Some((binding,c))=bridge.offered_host_hd_combined_topology()else{return Ok(false);};
        let(b,offered)=self.offered_hd_combined_topology(bridge).ok_or("actual combined offered rows missing")?;
        let(_,view,current,clock)=self.confirmed_hd_combined_topology(bridge)?;
        if b!=binding||!offered.matches_challenge(c)||!offered.same_topology(&current){return Err("actual combined dynamic paid roster differs".into());}
        let rows=native.host_rows(bridge,self,&current)?;
        if rows.len()!=view.robots().len()||rows.iter().zip(view.robots()).any(|(r,v)|r.id!=v.id.0||r.kind!=dynamic_robot_kind(v.kind)
            ||r.ground.to_array().map(f64::to_bits)!=v.ground.to_array().map(f64::to_bits)||r.activity!=dynamic_robot_activity(v.activity)
            ||r.confirmed_m2.to_bits()!=v.last_confirmed_m2.to_bits()){
            return Err("actual native combined robot rows differ from confirmed paid owner".into());
        }
        let pack=match (self.jetpack_owned(),self.jetpack_record(),self.jetpack_thrust(),self.jetpack_profile()){
            (false,None,None,Some(_))=>None,
            (true,Some(record),Some(thrust),Some(profile))=>{
                let reserve_s=f64::from_bits(record.reserve_bits);
                if reserve_s>profile.reserve_capacity_s(){return Err("actual combined pack reserve exceeds frozen terms".into());}
                Some(crate::transport::CombinedDynamicJetpackRead{reserve_s,thrust,ignition:record.ignition_sequence})
            },_=>return Err("actual combined pack ownership/readback differs".into()),
        };
        if !native.host_pack_matches(bridge,self,pack){return Err("actual combined native pack source not current".into());}
        let frame=crate::transport::HdCombinedDynamicFrame::new(binding,c,current.source,clock,rows,pack).map_err(|e|e.to_string())?;
        bridge.publish_host_hd_combined_dynamic(frame)
    }
    /// Exact current actual local scene plus typed original Station proof;
    /// no raw ACK, hash-only comparison or missing dynamic robots accepted.
    pub(crate) fn grant_hd_combined_topology(&self,bridge:&mut GlobalSessionBridge,station:&crate::native_station::CombinedStationPhysicalRead,
        native:&impl HdCombinedNativeSceneWitness)->Result<bool,String>{
        let current=self.pending_hd_combined_topology_native_request(bridge)?.ok_or("actual current V17 Host request missing")?;
        if !bridge.local_split_selected()&&!bridge.host_hd_combined_dynamic_acknowledged(current.binding,current.challenge){return Ok(false);}
        let Some(dynamic)=bridge.host_hd_combined_dynamic_current_sent()else{return Ok(false);};
        if dynamic.binding()!=current.binding||dynamic.frontier().challenge!=current.challenge||dynamic.frontier().source!=current.current.source||dynamic.clock()!=current.clock{return Ok(false);}
        if !station.matches_host_request(bridge,&current)||!native.matches_host_request(bridge,&current,station)
            ||!native.matches_host_request_dynamic(bridge,&current,station,dynamic){return Err("actual combined Host native static/dynamic proof incomplete".into());}
        // Shared native geometry really is both local views' source. Admit
        // the local challenge only AFTER the same typed static and dynamic
        // proof, instead of inventing a remote ACK.
        if bridge.local_split_selected(){
            let frontier=dynamic.frontier();
            bridge.confirm_local_split_topology(current.binding,current.challenge,frontier)?;
        }
        bridge.grant_host_hd_combined_topology(current.binding,current.challenge,current.current.source,current.clock,current.current.revision,current.current.stamp)
    }

    /// Actual typed current Host rows for the exact pending peer ACK. Only
    /// use this request to check original native roots/paid collision;
    /// neither ACK nor request grants controls.
    pub(crate) fn pending_industry_topology_native_request(&self,bridge:&GlobalSessionBridge)->Result<Option<HostIndustryTopologyRequest>,String>{
        let Some((binding,challenge))=bridge.pending_host_industry_topology_ack()else{return Ok(None);};
        let(offered_binding,offered)=self.host_industry_topology_offer.as_ref().ok_or("actual offered Host topology rows missing")?;
        let(_,view)=self.confirmed_industry_view(bridge)?.ok_or("actual closed Host industry missing")?;
        let current=view.structural_read()?;
        let clock=bridge.confirmed_world_time().ok_or("actual Host topology clock unavailable")?;
        if *offered_binding!=binding||offered.world()!=binding.world||offered.source_sequence()!=challenge.source
            ||offered.confirmed_frame()!=challenge.frame||offered.revision()!=challenge.revision||offered.immutable_stamp()!=challenge.stamp
            ||!offered.same_topology(&current)||current.source_sequence()<challenge.source
            ||current.confirmed_frame()!=clock.confirmed_frame||clock.confirmed_frame<challenge.frame
            ||bridge.source_sequence()!=Some(current.source_sequence()){
            return Err("actual Host paid topology differs from exact offered rows".into());
        }
        Ok(Some(HostIndustryTopologyRequest{binding,challenge,current,clock,lifetime:self.ledger.authority_lifetime().clone()}))
    }
    /// Grant only with the opaque actual native proof (future constructor
    /// must check original propagated roots and installed obstacle set).
    /// Recheck owner lifetime, exact source/time and whole immutable rows.
    pub(crate) fn grant_industry_topology(&self,bridge:&mut GlobalSessionBridge,proof:HostIndustryTopologyProof)->Result<bool,String>{
        let current=self.pending_industry_topology_native_request(bridge)?.ok_or("actual current Host topology request missing")?;
        if !current.same(&proof.request){return Err("stale/foreign actual Host topology native proof".into());}
        bridge.grant_host_industry_topology(current.binding,current.challenge,current.current.source_sequence(),current.clock,
            current.current.revision(),current.current.immutable_stamp())
    }
    /// Stable previously sent exact rows for native local-root maintenance.
    /// Native must revoke if any original root or topology becomes invalid;
    /// returned candidate itself never constitutes readiness.
    pub(crate) fn offered_industry_topology(&self,bridge:&GlobalSessionBridge)->Option<(crate::transport::SessionBinding,&IndustryStructuralRead)>{
        self.check_bridge(bridge).ok()?;
        let(b,rows)=self.host_industry_topology_offer.as_ref()?;
        if bridge.host_industry_topology_binding()!=Some(*b)||!bridge.host_industry_topology_locked()
            ||self.industry.as_ref()?.supply().confirmed_topology_revision()!=rows.revision(){return None;}
        Some((*b,rows))
    }
    /// Trusted lifetime of the exact current offered Host topology. This
    /// token only keys detached monotone physical preparation; it is not ACK.
    pub(crate) fn offered_industry_topology_lifetime(&self,bridge:&GlobalSessionBridge)->Option<Arc<()>>{
        self.offered_industry_topology(bridge)?;
        Some(self.ledger.authority_lifetime().clone())
    }
    pub(crate) fn enable_industry_view_v14(&self,bridge:&mut GlobalSessionBridge)->Result<(),String>{
        self.check_bridge(bridge)?;
        if self.mode!=AuthorityMode::NormalHost||!bridge.compact_extended_network_selected()
            ||self.industry.is_none()||!self.profiles.world_time{
            return Err("V14 requires actual selected compact Extended Host industry".into());
        }
        bridge.enable_industry_view_v14()
    }
    /// Optional response to one authenticated peer demand at the existing
    /// closed owner frame. There is no second tick, payout or transport
    /// failure that can rollback already committed gameplay.
    pub(crate) fn sync_confirmed_industry_publication(&self,bridge:&mut GlobalSessionBridge)->bool{
        let Some(binding)=bridge.take_host_industry_view_request()else{return false;};
        let result=(||->Result<bool,String>{
            let(terms,view)=self.confirmed_industry_view(bridge)?.ok_or("actual selected Host industry missing")?;
            let clock=bridge.confirmed_world_time().ok_or("actual confirmed industry Host clock unavailable")?;
            if binding.world!=view.world()||clock.confirmed_frame!=view.confirmed_frame()
                ||bridge.source_sequence()!=Some(view.source_sequence()){
                return Err("foreign or stale actual closed Host industry read".into());
            }
            bridge.send_host_industry_view(binding,view.source_sequence(),clock,view.encode(&terms)?)
        })();
        match result{
            Ok(sent)=>{if sent{bridge.note_industry_view_wire_error(None);}sent}
            Err(error)=>{bridge.note_industry_view_wire_error(Some(error));false}
        }
    }
    pub(crate) fn confirmed_industry_view(&self,bridge:&GlobalSessionBridge)->Result<Option<(IndustryViewTerms,IndustryView)>,String>{
        self.check_bridge(bridge)?;
        if self.mode!=AuthorityMode::NormalHost||!bridge.compact_extended_network_selected()
            ||bridge.extended_active_frame().is_some()||!self.receipts.rows.is_empty(){
            return Err("industry network view requires actual selected closed Host frame".into());
        }
        let Some(industry)=self.industry.as_ref()else{return Ok(None);};
        let clock=bridge.confirmed_world_time().ok_or("actual confirmed industry Host clock unavailable")?;
        clock.validate(self.world.profile).map_err(str::to_string)?;
        let owner=self.read(bridge)?;
        if self.profiles.hd_combined_generator_network_selected(){
            if !matches_hd_combined_terms(&self.profiles,bridge)?||industry.generator_terms()!=self.generator_terms(){
                return Err("actual generator-inclusive Host industry terms differ".into());
            }
            Ok(Some(industry.capture_generator_confirmed_read(&owner,clock.confirmed_frame)?))
        }else{Ok(Some(industry.capture_confirmed_read(&owner,clock.confirmed_frame)?))}
    }
    pub(crate) fn progress_report(&self,bridge:&GlobalSessionBridge,scope:Scope,remaining:Option<f64>,price:Option<f64>)->Result<ProgressReport,String> {
        self.check_bridge(bridge)?;
        self.stats.as_ref().ok_or("progress stats unavailable")?.report(&self.read(bridge)?,scope,remaining,price)
    }
    /// Capture the exact direct foot and authenticated peer receipts already
    /// committed by the one bridge. Call before external fleet/robot work,
    /// then finish_confirmed_frame once after all actual operations.
    pub(crate) fn note_direct_receipts(&mut self,bridge:&GlobalSessionBridge,tick:&SessionTick)->Result<(),String> {
        self.check_bridge(bridge)?;
        if self.stats.is_none(){return Ok(());}
        let result=(|| {
            let direct=tick.confirmed_direct_receipts()?;
            let Some(frame)=tick.confirmed_world_frame else {
                if direct.is_empty(){return Ok(());}return Err("direct receipt lacks actual confirmed frame".into());
            };
            if bridge.extended_active_frame()!=Some(frame)||!self.receipts.rows.is_empty(){return Err("foreign or reordered direct receipt batch".into());}
            if direct.len()>MAX_PROGRESS_RECEIPTS{return Err("oversized direct receipt batch".into());}
            for r in direct {
                self.receipts.push(frame.frame,r.sequence,r.delta,StatsActor::Player(r.player),r.paid_after_m2,r.credited_euros)?;
            }
            Ok(())
        })();
        if let Err(e)=&result {self.fault=Some(format!("actual direct progress receipt observation failed: {e}"));}
        result
    }
    /// Canonical external callback supplies preimage/actual after-state and
    /// actual credited metadata before a later operation touches its tile.
    pub(crate) fn note_external_ground(&mut self,frame:ConfirmedWorldFrame,read:&ExternalGroundRead<'_>)->Result<(),String> {
        if self.stats.is_none(){return Ok(());}
        let result=self.receipts.push_external(frame,read);
        if let Err(e)=&result{self.fault=Some(format!("actual external progress receipt observation failed: {e}"));}
        result
    }
    /// All actual core/vehicle/robot ground receipts for this completed owner
    /// frame must already be in the bounded batch. No guessed attribution.
    pub(crate) fn observe_confirmed_frame(&mut self,bridge:&GlobalSessionBridge,frame:ConfirmedWorldFrame)->Result<Option<ObserveResult>,String> {
        self.check_bridge(bridge)?;
        if self.stats.is_none(){return Ok(None);}
        if bridge.extended_active_frame()!=Some(frame)||bridge.confirmed_world_time().is_none_or(|t|t.confirmed_frame!=frame.frame){
            return Err("foreign progress observation frame".into());
        }
        let view=PassiveOwner{world:self.world,forest:&self.forest,profile:bridge.profile(),mode:self.mode,
            frontier:bridge.source_sequence().ok_or("missing actual source")?,frost:bridge.surface().ok_or("missing actual frost")?,
            economy:bridge.economy().ok_or("missing actual wallet")?,ledger:&self.ledger,
            clock:FrameClock{tick:frame.frame,elapsed_s:frame.simulated_dt_s},receipts:&self.receipts.rows};
        let refs:Vec<_>=self.receipts.rows.iter().map(|r|ReceiptRef{sequence:r.sequence,delta:&r.delta}).collect();
        match self.stats.as_mut().expect("selected stats").observe_frame(&view,&refs) {
            Ok(result)=>{self.receipts.clear();Ok(Some(result))},
            Err(e)=>{self.fault=Some(format!("actual progress observation missing canonical evidence: {e}"));Err(e)},
        }
    }
    /// End exactly the one real frame after Fleet/robot/services/observers.
    /// Even purchase-only zero-dt events finish this serial once. No new tick.
    pub(crate) fn finish_confirmed_frame(&mut self,bridge:&mut GlobalSessionBridge,frame:ConfirmedWorldFrame)->Result<(),String> {
        self.check_bridge(bridge)?;
        if self.industry.as_ref().is_some_and(|s|s.last_tick()!=Some(frame.frame)) {
            return Err("industry not advanced on actual confirmed frame".into());
        }
        self.observe_confirmed_frame(bridge,frame)?;
        bridge.end_extended_frame(self.world,frame.frame)?;
        // Optional publication follows the real close, never runs industry
        // or world time a second time and never rejects a completed frame.
        let _=self.sync_confirmed_industry_publication(bridge);
        let _=self.sync_industry_topology_offer(bridge);
        Ok(())
    }
    /// Split the actual industry state from the one bridge/ledger; the real
    /// scene supplies station/placement/consumer/link witnesses.
    fn industry_view<'a,S:NativeIndustryScene>(&'a mut self,bridge:&'a mut GlobalSessionBridge,scene:&'a mut S)
        ->Result<(&'a mut IndustryState,IndustryLive<'a,S>),String> {
        self.check_bridge(bridge)?;
        if !scene.confirmed_robot_support_profile(&self.forest,self.robot_track_profile()){
            return Err("actual industry robot support binding unavailable or foreign".into());
        }
        if !scene.confirmed_generator_profile(&self.forest,self.generator_terms()){
            return Err("actual industry generator source binding unavailable or foreign".into());
        }
        let robot_mutation=self.industry.as_ref().is_some_and(|i|{
            use crate::global_session_bridge::{TopologyMutationTarget as Target,MutationProgress};
            let target=Target::Robot(i.robots().next_robot_id().0);
            bridge.topology_mutation_claimed(target)
                ||bridge.topology_mutation_progress(target)==Ok(MutationProgress::Ready)
                    &&scene.topology_mutation_peer_clear(bridge,target)
        });
        let robot_scene_ready=!self.profiles.hd_combined_network_selected()||self.local_robot_source_ready(bridge,scene)
            ||robot_mutation&&self.local_robot_exact_source(bridge,scene);
        let robot_work_scene_ready=!self.profiles.hd_combined_network_selected()||!bridge.topology_mutation_pending()
            &&(self.local_robot_source_ready(bridge,scene)||self.combined_robot_base_ready(bridge)
                &&bridge.host_industry_topology_binding().is_none_or(|b|bridge.host_industry_topology_control_ready(b))
                &&self.robot_track_profile().is_some_and(|p|scene.combined_host_robot_work_source(bridge,p)));
        let industry=self.industry.as_mut().ok_or("industry capability unavailable")?;
        let view=IndustryLive{world:self.world,forest:&self.forest,bridge,ledger:&mut self.ledger,scene,robot_scene_ready,robot_work_scene_ready,
            receipts:self.stats.is_some().then_some(&mut self.receipts),admission:None};
        Ok((industry,view))
    }
    pub(crate) fn reveal_field(&mut self,bridge:&mut GlobalSessionBridge,scene:&mut impl NativeIndustryScene,
        id:GasFieldId,ground:DVec3)->Result<(),String> {
        let target=crate::global_session_bridge::TopologyMutationTarget::RevealField(id.0);
        if bridge.host_industry_topology_locked()&&!scene.topology_mutation_peer_clear(bridge,target){return Err("actual quiesced peer field witness missing".into());}
        let claimed=bridge.claim_topology_mutation(target)?;
        let result=(||{let (industry,view)=self.industry_view(bridge,scene)?;industry.reveal_field(&view,id,ground)})();
        if claimed{bridge.complete_topology_mutation(target)?;}result
    }
    pub(crate) fn quote_build(&mut self,bridge:&mut GlobalSessionBridge,scene:&mut impl NativeIndustryScene,
        kind:BuildKind,ground:DVec3)->Result<BuildQuote,String> {
        if !bridge.topology_mutation_quote_allowed(){return Err("physical topology quote unavailable on current immutable peer lease".into());}
        let (industry,view)=self.industry_view(bridge,scene)?;industry.quote_build(&view,0,ground,kind)
    }
    pub(crate) fn buy_building(&mut self,bridge:&mut GlobalSessionBridge,scene:&mut impl NativeIndustryScene,
        quote:BuildQuote)->Result<BuildingId,String> {
        let target=crate::global_session_bridge::TopologyMutationTarget::Building(quote.building().id.0);
        if bridge.host_industry_topology_locked()&&!scene.topology_mutation_peer_clear(bridge,target){return Err("actual quiesced peer does not clear this exact current building/links".into());}
        let claimed=bridge.claim_topology_mutation(target)?;
        let result=(||{
            let (industry,mut view)=self.industry_view(bridge,scene)?;
            let item=IndustryItem::Building{id:quote.building().id,kind:quote.building().kind};
            let token=view.ledger.admit_industry(view.world,item)?;let order=token.order();view.admission=Some(token);
            let result=industry.buy_building(&mut view,quote,global_supply::OrderId{player:order.player,seq:order.seq});
            view.settle_denial()?;result
        })();
        if claimed{bridge.complete_topology_mutation(target)?;}result
    }
    fn combined_robot_base_ready(&self,bridge:&GlobalSessionBridge)->bool{
        self.mode==AuthorityMode::NormalHost&&self.profiles.hd_combined_network_selected()&&bridge.role()==SessionRole::Host
            &&!self.station_activation_pending&&!bridge.hd_network_quarantined()&&bridge.fault().is_none()
            &&bridge.hd_combined_station_rebind_pending().is_none()&&bridge.extended_world_identity()==Some(self.world)
            &&bridge.extended_active_frame().is_none_or(|f|bridge.confirmed_world_time().is_some_and(|t|t.confirmed_frame==f.frame))
    }
    fn local_robot_exact_source(&self,bridge:&GlobalSessionBridge,scene:&impl NativeIndustryScene)->bool{
        self.mode==AuthorityMode::NormalSolo||self.combined_robot_base_ready(bridge)
            &&self.robot_track_profile().is_some_and(|p|scene.combined_host_robot_source(bridge,p))
    }
    fn local_robot_source_ready(&self,bridge:&GlobalSessionBridge,scene:&impl NativeIndustryScene)->bool{
        self.local_robot_exact_source(bridge,scene)&&bridge.host_industry_topology_binding().is_none_or(|b|bridge.host_industry_topology_control_ready(b))
    }
    pub(crate) fn quote_robot(&mut self,bridge:&mut GlobalSessionBridge,scene:&mut impl NativeIndustryScene,
        kind:RobotKind,ground:DVec3)->Result<RobotQuote,String> {
        use crate::global_session_bridge::{TopologyMutationTarget as Target,MutationProgress};
        let target=Target::Robot(self.industry.as_ref().ok_or("actual industry unavailable")?.robots().next_robot_id().0);
        let exact_requote=bridge.topology_mutation_progress(target)==Ok(MutationProgress::Ready)
            &&self.local_robot_exact_source(bridge,scene)&&scene.topology_mutation_peer_clear(bridge,target);
        if !bridge.topology_mutation_quote_allowed()||!self.local_robot_source_ready(bridge,scene)&&!exact_requote{
            return Err("actual local robot source/current quote lease unavailable".into());
        }
        let(industry,view)=self.industry_view(bridge,scene)?;industry.quote_robot(&view,0,kind,ground)
    }
    pub(crate) fn buy_robot(&mut self,bridge:&mut GlobalSessionBridge,scene:&mut impl NativeIndustryScene,
        kind:RobotKind,ground:DVec3)->Result<RobotId,String> {
        let target=crate::global_session_bridge::TopologyMutationTarget::Robot(self.industry.as_ref().ok_or("actual industry unavailable")?.robots().next_robot_id().0);
        if !self.local_robot_exact_source(bridge,scene)||bridge.host_industry_topology_locked()&&!scene.topology_mutation_peer_clear(bridge,target){return Err("actual current robot source/quiesced peer spawn clearance missing".into());}
        let claimed=bridge.claim_topology_mutation(target)?;
        let result=(||{
            let (industry,mut view)=self.industry_view(bridge,scene)?;
            let token=view.ledger.admit_industry(view.world,IndustryItem::Robot{id:industry.robots().next_robot_id(),kind})?;
            let order=token.order();view.admission=Some(token);
            let result=industry.buy_robot(&mut view,kind,ground,global_supply::OrderId{player:order.player,seq:order.seq});
            view.settle_denial()?;result
        })();
        if claimed{bridge.complete_topology_mutation(target)?;}result
    }
    pub(crate) fn assign_robot(&mut self,bridge:&mut GlobalSessionBridge,scene:&mut impl NativeIndustryScene,
        id:RobotId,route:Vec<FrostCell>)->Result<JobId,String>{
        if !self.local_robot_source_ready(bridge,scene){return Err("actual native local robot control source unavailable".into());}
        let(industry,view)=self.industry_view(bridge,scene)?;industry.assign_robot(&view,0,id,route)
    }
    pub(crate) fn pause_robot(&mut self,bridge:&mut GlobalSessionBridge,scene:&mut impl NativeIndustryScene,
        id:RobotId,paused:bool)->Result<(),String>{
        if !self.local_robot_source_ready(bridge,scene){return Err("actual native local robot control source unavailable".into());}
        let(industry,view)=self.industry_view(bridge,scene)?;industry.pause_robot(&view,0,id,paused)
    }
    pub(crate) fn cancel_robot(&mut self,bridge:&mut GlobalSessionBridge,scene:&mut impl NativeIndustryScene,
        id:RobotId)->Result<(),String>{
        if !self.local_robot_source_ready(bridge,scene){return Err("actual native local robot control source unavailable".into());}
        let(industry,view)=self.industry_view(bridge,scene)?;industry.cancel_robot(&view,0,id)
    }
    pub(crate) fn tick_industry(&mut self,bridge:&mut GlobalSessionBridge,scene:&mut impl NativeIndustryScene,
        frame:ConfirmedWorldFrame)->Result<Option<IndustryFrame>,String> {
        self.check_bridge(bridge)?;
        if self.industry.is_none(){return Ok(None);}
        if bridge.extended_active_frame()!=Some(frame)||bridge.confirmed_world_time().is_none_or(|t|t.confirmed_frame!=frame.frame){
            return Err("industry tick requires actual current confirmed authority frame".into());
        }
        let route_factor=self.research_effects().map_or(1.0,|e|e.autonomous_route_efficiency);
        let robot_efficiency=if self.profiles.paged_robot_research_selected(){self.research_effects().map_or(1.,|e|e.machine_drive_efficiency)}else{1.};
        let sun=self.profiles.industry_environment.as_ref().ok_or("actual frozen industry sunlight missing")?
            .sun_direction(&self.forest,frame.phase_tick)?;
        let (industry,mut view)=self.industry_view(bridge,scene)?;
        if industry.last_tick()==Some(frame.frame){return Ok(None);}
        industry.tick_with_local_sunlight_and_robot_efficiency(&mut view,frame.frame,frame.simulated_dt_s,route_factor,robot_efficiency,|building|{
            let up=building.ground.try_normalize().ok_or("invalid actual solar radial")?;
            Ok(up.dot(sun).clamp(0.0,1.0))
        }).map(Some)
    }
}

/// Exact V17 byte tuple retained. V19 has a distinct selected domain
/// over the same typed immutable rows, including BOTH generator link IDs.
fn hd_combined_static_stamp(world:WorldIdentity,station:crate::transport::CombinedStationRead,revision:u64,
    fields:&[(GasFieldId,[u64;3])],buildings:&[(BuildingId,BuildKind,[u64;3])],robots:&[(RobotId,RobotKind)],
    generator_selected:bool)->Result<u64,String>{
    let stage=match station.stage{crate::transport::CombinedStationStage::Base=>0u8,crate::transport::CombinedStationStage::Workshop=>1,crate::transport::CombinedStationStage::Hangar=>2};
    let paid=station.paid.map(|p|(p.source,p.frame));
    let bytes=postcard::to_stdvec(&(world.epoch,world.profile,station.terms_stamp,station.fleet_model_tag,stage,paid,revision,fields,buildings,robots)).map_err(|e|e.to_string())?;
    let domain: &[u8]=if generator_selected{b"ForestHDCombinedTopology/static-v2"}else{b"ForestHDCombinedTopology/static-v1"};
    let stamp=domain.iter().chain(&bytes).fold(0xcbf2_9ce4_8422_2325,|h,&v|(h^u64::from(v)).wrapping_mul(0x0000_0100_0000_01b3));
    if stamp==0{return Err("zero actual combined static stamp".into());}
    Ok(stamp)
}
#[cfg(test)]
mod combined_generator_static_regressions{
    use super::*;
    #[test]
    fn generator_static_domain_seals_both_links_and_preserves_old_tuple(){
        let world=WorldIdentity{epoch:3,profile:7};
        let station=crate::transport::CombinedStationRead{terms_stamp:9,fleet_model_tag:8,stage:crate::transport::CombinedStationStage::Base,paid:None};
        let fields=vec![(GasFieldId(0),[1,2,3])];
        let legacy=vec![(BuildingId(0),BuildKind::Gasanschluss{field:GasFieldId(0)},[1,2,3]),
            (BuildingId(1),BuildKind::Speicher,[4,5,6])];
        let robots=vec![(RobotId(0),RobotKind::Small)];
        let old_tuple=postcard::to_stdvec(&(world.epoch,world.profile,station.terms_stamp,station.fleet_model_tag,0u8,
            None::<(u64,u64)>,2u64,&fields,&legacy,&robots)).unwrap();
        let old=b"ForestHDCombinedTopology/static-v1".iter().chain(&old_tuple).fold(0xcbf2_9ce4_8422_2325u64,|h,&v|(h^u64::from(v)).wrapping_mul(0x0000_0100_0000_01b3));
        assert_eq!(old,hd_combined_static_stamp(world,station,2,&fields,&legacy,&robots,false).unwrap());
        assert_ne!(old,hd_combined_static_stamp(world,station,2,&fields,&legacy,&robots,true).unwrap());
        let mut rows=legacy;
        rows.push((BuildingId(2),BuildKind::GasGenerator{from:BuildingId(0),speicher:BuildingId(1)},[9,8,7]));
        let sealed=hd_combined_static_stamp(world,station,3,&fields,&rows,&robots,true).unwrap();
        rows[2].1=BuildKind::GasGenerator{from:BuildingId(4),speicher:BuildingId(1)};
        assert_ne!(sealed,hd_combined_static_stamp(world,station,3,&fields,&rows,&robots,true).unwrap());
        rows[2].1=BuildKind::GasGenerator{from:BuildingId(0),speicher:BuildingId(4)};
        assert_ne!(sealed,hd_combined_static_stamp(world,station,3,&fields,&rows,&robots,true).unwrap());
    }
}

/// V17/V19 exact immutable structural subset. Source/time may advance, but
/// exact stationary rows, Stage purchase frontier, and paid dynamic identity
/// inventory must remain equal throughout this actual challenge lease.
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct HdCombinedStaticRead{
    world:WorldIdentity,source:u64,frame:u64,revision:u64,stamp:u64,station:crate::transport::CombinedStationRead,generator_selected:bool,
    fields:Vec<(GasFieldId,[u64;3])>,buildings:Vec<(BuildingId,BuildKind,[u64;3])>,robots:Vec<(RobotId,RobotKind)>,
}
impl HdCombinedStaticRead{
    fn from_view(station:crate::transport::CombinedStationRead,view:&IndustryView,generator_selected:bool)->Result<Self,String>{
        // V17 remains FRINDVW1. V19 has a separate typed body schema
        // even at zero buildings, and includes BOTH generator link IDs in
        // the immutable BuildKind rows validated by IndustryView.
        if view.generator_selected()!=generator_selected||view.buildings().iter().any(|b|match b.kind{
            BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}|BuildKind::Speicher|BuildKind::Solarzelle{..}=>false,
            BuildKind::GasGenerator{from,speicher}=>!generator_selected||from==speicher,
        }){
            return Err("foreign selected combined HD generator/schema topology".into());
        }
        let world=view.world();let source=view.source_sequence();let frame=view.confirmed_frame();let revision=view.topology_revision();
        let fields:Vec<_>=view.fields().iter().map(|f|(f.id,f.ground.to_array().map(f64::to_bits))).collect();
        let buildings:Vec<_>=view.buildings().iter().map(|b|(b.id,b.kind,b.ground.to_array().map(f64::to_bits))).collect();
        let robots:Vec<_>=view.robots().iter().map(|r|(r.id,r.kind)).collect();
        let stamp=hd_combined_static_stamp(world,station,revision,&fields,&buildings,&robots,generator_selected)?;
        Ok(Self{world,source,frame,revision,stamp,station,generator_selected,fields,buildings,robots})
    }
    fn matches_challenge(&self,c:crate::transport::HdCombinedTopologyChallenge)->bool{
        (self.source,self.frame,self.revision,self.stamp)==(c.source,c.frame,c.industry_revision,c.static_stamp)
    }
    pub(crate) fn same_topology(&self,next:&Self)->bool{
        self.world==next.world&&self.revision==next.revision&&self.stamp==next.stamp&&self.station==next.station
            &&self.generator_selected==next.generator_selected&&self.fields==next.fields&&self.buildings==next.buildings&&self.robots==next.robots
    }
    pub(crate) fn world(&self)->WorldIdentity{self.world}
    pub(crate) fn source(&self)->u64{self.source}
    pub(crate) fn frame(&self)->u64{self.frame}
    pub(crate) fn station(&self)->crate::transport::CombinedStationRead{self.station}
    pub(crate) fn generator_selected(&self)->bool{self.generator_selected}
    pub(crate) fn requires_dynamic_robot_proof(&self)->bool{!self.robots.is_empty()}
    pub(crate) fn fields(&self)->&[(GasFieldId,[u64;3])]{&self.fields}
    pub(crate) fn buildings(&self)->&[(BuildingId,BuildKind,[u64;3])]{&self.buildings}
    pub(crate) fn robots(&self)->&[(RobotId,RobotKind)]{&self.robots}
}
pub(crate) struct HostHdCombinedTopologyRequest{
    binding:crate::transport::SessionBinding,challenge:crate::transport::HdCombinedTopologyChallenge,
    current:HdCombinedStaticRead,view:IndustryView,clock:WorldTimeSnapshot,lifetime:Arc<()>,
}
impl HostHdCombinedTopologyRequest{
    pub(crate) fn binding(&self)->crate::transport::SessionBinding{self.binding}
    pub(crate) fn challenge(&self)->crate::transport::HdCombinedTopologyChallenge{self.challenge}
    pub(crate) fn structural(&self)->&HdCombinedStaticRead{&self.current}
    pub(crate) fn view(&self)->&IndustryView{&self.view}
    pub(crate) fn clock(&self)->WorldTimeSnapshot{self.clock}
    pub(crate) fn lifetime(&self)->&Arc<()>{&self.lifetime}
}
pub(crate) struct GuestHdCombinedTopologyCandidate{
    binding:crate::transport::SessionBinding,challenge:crate::transport::HdCombinedTopologyChallenge,
    lease:Arc<()>,structural:HdCombinedStaticRead,view:IndustryView,
}
impl GuestHdCombinedTopologyCandidate{
    pub(crate) fn binding(&self)->crate::transport::SessionBinding{self.binding}
    pub(crate) fn challenge(&self)->crate::transport::HdCombinedTopologyChallenge{self.challenge}
    pub(crate) fn lease(&self)->&Arc<()>{&self.lease}
    pub(crate) fn structural(&self)->&HdCombinedStaticRead{&self.structural}
    pub(crate) fn view(&self)->&IndustryView{&self.view}
}
fn dynamic_robot_kind(k:RobotKind)->crate::transport::CombinedDynamicRobotKind{match k{
    RobotKind::Small=>crate::transport::CombinedDynamicRobotKind::Small,RobotKind::Large=>crate::transport::CombinedDynamicRobotKind::Large,
}}
fn dynamic_robot_activity(a:crate::global_automation::RobotActivity)->crate::transport::CombinedDynamicRobotActivity{
    use crate::{global_automation::RobotActivity as A,transport::CombinedDynamicRobotActivity as D};match a{
        A::Idle=>D::Idle,A::Paused=>D::Paused,A::WaitingSupply=>D::WaitingSupply,A::Blocked=>D::Blocked,
        A::Travelling=>D::Travelling,A::Working=>D::Working,A::Complete=>D::Complete,
    }
}
/// Native-only actual dynamic witness. Wrong-role methods fail closed by
/// default. No raw wire, GUI state or synthetic pose can confirm geometry.
pub(crate) trait HdCombinedNativeDynamicWitness{
    fn host_rows(&self,_bridge:&GlobalSessionBridge,_owner:&ExtendedSessionOwner,_static_read:&HdCombinedStaticRead)
        ->Result<Vec<crate::transport::CombinedDynamicRobotRead>,String>{Err("actual native combined Host robot rows unavailable".into())}
    fn host_pack_matches(&self,_bridge:&GlobalSessionBridge,_owner:&ExtendedSessionOwner,_pack:Option<crate::transport::CombinedDynamicJetpackRead>)->bool{false}
    fn matches_guest_dynamic(&self,_bridge:&GlobalSessionBridge,_static_read:&GuestHdCombinedTopologyRead,_frame:&crate::transport::HdCombinedDynamicFrame)->bool{false}
}
/// Actual selected Guest immutable dynamic read. No local mutable robot or
/// paid pack resource, no position prediction, grant or actor control.
#[derive(Resource)]
pub(crate) struct GuestHdCombinedDynamicRead{
    world:WorldIdentity,robot_max:[f64;2],pack_capacity:f64,candidate:Option<crate::transport::HdCombinedDynamicFrame>,
}
impl GuestHdCombinedDynamicRead{
    pub(crate) fn new(terms:&HdCombinedGuestTerms,bridge:&GlobalSessionBridge)->Result<Self,String>{
        if bridge.role()!=SessionRole::Guest||bridge.extended_world_identity()!=Some(terms.world)||!matches_hd_combined_terms(&terms.profiles,bridge)?{
            return Err("foreign actual combined Guest dynamic immutable terms".into());}
        let robot_max=[RobotKind::Small,RobotKind::Large].map(|kind|{let p=terms.industry_settings().robots.profile(kind);p.breite_m*p.tempo_m_pro_s*crate::global_automation::MAX_TICK_S});
        if robot_max.iter().any(|v|!v.is_finite()||*v<=0.){return Err("invalid actual combined Guest frozen robot terms".into());}
        Ok(Self{world:terms.world,robot_max,pack_capacity:terms.jetpack_profile().reserve_capacity_s(),candidate:None})
    }
    pub(crate) fn sync(&mut self,bridge:&mut GlobalSessionBridge,static_read:&GuestHdCombinedTopologyRead)->Result<(),String>{
        let Some(packet)=bridge.guest_hd_combined_dynamic_current().cloned()else{self.candidate=None;bridge.clear_guest_hd_combined_dynamic_native();return Ok(());};
        let Some(current)=static_read.candidate(bridge)else{self.candidate=None;bridge.clear_guest_hd_combined_dynamic_native();return Ok(());};
        let f=packet.frontier();let roster=current.structural().robots();
        let mut valid=packet.binding()==current.binding()&&packet.binding().world==self.world&&f.challenge==current.challenge()
            &&packet.robots().len()==roster.len()&&packet.robots().iter().zip(roster).all(|(r,(id,kind))|{
                let max=self.robot_max[if *kind==RobotKind::Small{0}else{1}];
                r.id==id.0&&r.kind==dynamic_robot_kind(*kind)&&r.confirmed_m2<=max+(max*1e-10).max(1e-10)
                    &&(r.confirmed_m2>0.)==(r.activity==crate::transport::CombinedDynamicRobotActivity::Working)
            })&&packet.jetpack().is_none_or(|p|p.reserve_s<=self.pack_capacity);
        // If this is exactly the captured static offer frame, its separate
        // authenticated FRINDVW1 read must agree with the same actual data.
        if f.source==current.structural().source()&&f.frame==current.structural().frame(){
            valid&=packet.robots().iter().zip(current.view().robots()).all(|(r,v)|r.id==v.id.0&&r.kind==dynamic_robot_kind(v.kind)
                &&r.ground.to_array().map(f64::to_bits)==v.ground.to_array().map(f64::to_bits)&&r.activity==dynamic_robot_activity(v.activity)
                &&r.confirmed_m2.to_bits()==v.last_confirmed_m2.to_bits());
        }
        if !valid{self.candidate=None;bridge.clear_guest_hd_combined_dynamic_native();let _=bridge.revoke_guest_hd_combined_topology();
            return Err("foreign current combined dynamic paid roster/terms".into());}
        if self.candidate.as_ref().is_none_or(|old|old.binding()!=packet.binding()||old.frontier()!=f){bridge.clear_guest_hd_combined_dynamic_native();}
        self.candidate=Some(packet);Ok(())
    }
    pub(crate) fn candidate(&self,bridge:&GlobalSessionBridge,static_read:&GuestHdCombinedTopologyRead)->Option<&crate::transport::HdCombinedDynamicFrame>{
        let stored=self.candidate.as_ref()?;let actual=bridge.guest_hd_combined_dynamic_current()?;let s=static_read.candidate(bridge)?;
        (stored.binding()==actual.binding()&&stored.frontier()==actual.frontier()&&stored.binding()==s.binding()
            &&stored.frontier().challenge==s.challenge()).then_some(stored)
    }
    pub(crate) fn initial_candidate(&self,bridge:&GlobalSessionBridge,static_read:&GuestHdCombinedTopologyRead)->Option<&crate::transport::HdCombinedDynamicFrame>{
        self.candidate(bridge,static_read) // exact current only; never stale bootstrap geometry
    }
    pub(crate) fn confirm_native_current(&self,bridge:&mut GlobalSessionBridge,static_read:&GuestHdCombinedTopologyRead,native:&impl HdCombinedNativeDynamicWitness)->Result<bool,String>{
        let Some(frame)=self.candidate(bridge,static_read)else{bridge.clear_guest_hd_combined_dynamic_native();return Ok(false);};
        if !native.matches_guest_dynamic(bridge,static_read,frame){bridge.clear_guest_hd_combined_dynamic_native();return Ok(false);}
        let(b,c,_,_,lease)=bridge.guest_hd_combined_topology_frontier().ok_or("actual combined Guest dynamic lease missing")?;
        if (b,c)!=(frame.binding(),frame.frontier().challenge){return Err("actual combined dynamic proof changed".into());}
        bridge.confirm_guest_hd_combined_dynamic_native(b,frame.frontier(),&lease)
    }
    pub(crate) fn acknowledge(&self,bridge:&mut GlobalSessionBridge,static_read:&GuestHdCombinedTopologyRead,native:&impl HdCombinedNativeDynamicWitness)->Result<bool,String>{
        self.confirm_native_current(bridge,static_read,native)
    }
    pub(crate) fn clear(&mut self,bridge:&mut GlobalSessionBridge){self.candidate=None;bridge.clear_guest_hd_combined_dynamic_native();}
}

/// Actual native-only composite read; implementations must independently
/// certify the visible original Industry root/geometry, exact current
/// paid obstacles and local modality sources. Station is a separate opaque
/// concrete read and the canonical owner/Guest frontier is rechecked here.
/// No wire/boolean payload is a substitute for this native source witness.
pub(crate) trait HdCombinedNativeSceneWitness{
    fn matches_host_pending(&self,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,station:&crate::native_station::CombinedStationPhysicalRead)->bool;
    fn matches_host_request(&self,bridge:&GlobalSessionBridge,request:&HostHdCombinedTopologyRequest,station:&crate::native_station::CombinedStationPhysicalRead)->bool;
    fn matches_guest(&self,bridge:&GlobalSessionBridge,read:&GuestHdCombinedTopologyRead,station:&crate::native_station::CombinedStationPhysicalRead)->bool;
    fn matches_host_pending_dynamic(&self,_bridge:&GlobalSessionBridge,_owner:&ExtendedSessionOwner,_station:&crate::native_station::CombinedStationPhysicalRead)->bool{false}
    fn matches_host_request_dynamic(&self,_bridge:&GlobalSessionBridge,_request:&HostHdCombinedTopologyRequest,
        _station:&crate::native_station::CombinedStationPhysicalRead,_frame:&crate::transport::HdCombinedDynamicFrame)->bool{false}
    fn matches_guest_dynamic(&self,_bridge:&GlobalSessionBridge,_read:&GuestHdCombinedTopologyRead,
        _station:&crate::native_station::CombinedStationPhysicalRead,_frame:&crate::transport::HdCombinedDynamicFrame)->bool{false}
}
/// Guest typed read preparation. No writable local station/robot/industry.
/// Only its actual current concrete native proof may send the reliable ACK.
#[derive(Resource)]
pub(crate) struct GuestHdCombinedTopologyRead{
    world:WorldIdentity,terms:IndustryViewTerms,station_stamp:u64,fleet_model_tag:u64,
    generator:Option<FrozenGasGeneratorTerms>,candidate:Option<GuestHdCombinedTopologyCandidate>,
}
impl GuestHdCombinedTopologyRead{
    pub(crate) fn new(terms:&HdCombinedGuestTerms,bridge:&GlobalSessionBridge)->Result<Self,String>{
        if bridge.role()!=SessionRole::Guest||bridge.extended_world_identity()!=Some(terms.world)||!matches_hd_combined_terms(&terms.profiles,bridge)?{
            return Err("foreign actual combined Guest frozen source".into());
        }
        let station=terms.station_selection();
        let generator=terms.generator_terms();
        let view_terms=if generator.is_some(){IndustryViewTerms::new_generator_selected(terms.world,bridge.profile().identity(),terms.industry_settings())?}
            else{IndustryViewTerms::new(terms.world,bridge.profile().identity(),terms.industry_settings())?};
        Ok(Self{world:terms.world,terms:view_terms,
            station_stamp:crate::transport::hd_combined_station_terms_stamp(station.frozen_bytes()).map_err(|e|e.to_string())?,
            fleet_model_tag:station.fleet_model_tag(),generator,candidate:None})
    }
    pub(crate) fn generator_terms(&self)->Option<FrozenGasGeneratorTerms>{self.generator}
    pub(crate) fn sync(&mut self,bridge:&mut GlobalSessionBridge)->Result<(),String>{
        let Some((binding,c,source,clock,lease))=bridge.guest_hd_combined_topology_frontier()else{self.candidate=None;return Ok(());};
        if self.candidate.as_ref().is_some_and(|p|p.binding!=binding||p.challenge!=c||!Arc::ptr_eq(&p.lease,&lease)){self.candidate=None;}
        let Some(packet)=bridge.take_guest_hd_combined_topology_offer()else{return Ok(());};
        let result=(||->Result<GuestHdCombinedTopologyCandidate,String>{
            clock.validate(binding.world.profile).map_err(str::to_string)?;
            if binding.world!=self.world||packet.binding()!=binding||packet.challenge()!=c||source<c.source||clock.confirmed_frame<c.frame{
                return Err("foreign current combined Guest offer frontier".into());
            }
            let station=packet.station();
            if station.terms_stamp!=self.station_stamp||station.fleet_model_tag!=self.fleet_model_tag{return Err("combined original station immutable terms mismatch".into());}
            let selected=self.generator.is_some();
            if packet.generator_selected()!=selected||self.terms.generator_selected()!=selected{
                return Err("foreign actual combined Guest generator body schema".into());
            }
            let view=IndustryView::decode(&self.terms,c.source,c.frame,packet.industry_body())?;
            let structural=HdCombinedStaticRead::from_view(station,&view,selected)?;
            if !structural.matches_challenge(c)||usize::from(packet.robot_count())!=structural.robots.len()
                ||packet.requires_dynamic_robot_proof()!=structural.requires_dynamic_robot_proof(){return Err("combined exact static/dynamic inventory mismatch".into());}
            Ok(GuestHdCombinedTopologyCandidate{binding,challenge:c,lease,structural,view})
        })();
        match result{Ok(candidate)=>{self.candidate=Some(candidate);Ok(())},Err(error)=>{
            self.candidate=None;let _=bridge.revoke_guest_hd_combined_topology();Err(error)
        }}
    }
    pub(crate) fn candidate(&self,bridge:&GlobalSessionBridge)->Option<&GuestHdCombinedTopologyCandidate>{
        let p=self.candidate.as_ref()?;let(b,c,_,_,lease)=bridge.guest_hd_combined_topology_frontier()?;
        (p.binding==b&&p.challenge==c&&Arc::ptr_eq(&p.lease,&lease)).then_some(p)
    }
    pub(crate) fn acknowledge(&self,bridge:&mut GlobalSessionBridge,station:&crate::native_station::CombinedStationPhysicalRead,
        native:&impl HdCombinedNativeSceneWitness)->Result<bool,String>{
        let candidate=self.candidate(bridge).ok_or("actual combined Guest current offer missing")?;
        let (binding,c,source,clock,lease)=bridge.guest_hd_combined_topology_frontier().ok_or("actual combined Guest current frontier missing")?;
        let Some(dynamic)=bridge.guest_hd_combined_dynamic_current()else{return Ok(false);};
        if !bridge.guest_hd_combined_dynamic_acknowledged(){return Ok(false);}
        if dynamic.binding()!=candidate.binding()||dynamic.frontier().challenge!=candidate.challenge()
            ||!station.matches_guest(bridge,self)||!native.matches_guest(bridge,self,station)
            ||!native.matches_guest_dynamic(bridge,self,station,dynamic){return Err("actual combined Guest native static/dynamic proof incomplete".into());}
        bridge.ack_guest_hd_combined_topology(binding,c,source,clock,&lease)
    }
    pub(crate) fn release_hd_combined_guest_activation(&self,bridge:&mut GlobalSessionBridge,controls:&mut GlobalSessionControls,
        proof:&impl HdCombinedActivationWitness,station:&crate::native_station::CombinedStationPhysicalRead,native:&impl HdCombinedNativeSceneWitness)->Result<(),String>{
        let candidate=self.candidate(bridge).ok_or("actual combined Guest current offer missing")?;
        let dynamic=bridge.guest_hd_combined_dynamic_current().ok_or("actual current combined Guest dynamic read missing")?;
        if dynamic.binding()!=candidate.binding()||dynamic.frontier().challenge!=candidate.challenge()||!bridge.guest_hd_combined_topology_acknowledged()
            ||!bridge.guest_hd_combined_dynamic_acknowledged()||!bridge.guest_industry_topology_control_ready()||!bridge.matches_hd_combined_activation(proof)
            ||!station.matches_guest(bridge,self)||proof.hd_combined_station_terms()!=station.terms()
            ||proof.hd_combined_paid_wings()!=station.stage().paid_wings().len()||!native.matches_guest(bridge,self,station)
            ||!native.matches_guest_dynamic(bridge,self,station,dynamic){
            return Err("actual combined Guest current native scene/Grant incomplete".into());}
        controls.release_hd_combined_activation(bridge,proof)
    }
    pub(crate) fn revoke(&mut self,bridge:&mut GlobalSessionBridge)->Result<bool,String>{
        self.candidate=None;bridge.revoke_guest_hd_combined_topology()
    }

}

/// Actual outstanding Host request for a future native physical proof.
/// Full row equality and current owner lifetime are private.
pub(crate) struct HostIndustryTopologyRequest{
    binding:crate::transport::SessionBinding,challenge:crate::transport::IndustryTopologyChallenge,
    current:IndustryStructuralRead,clock:WorldTimeSnapshot,lifetime:Arc<()>,
}
impl HostIndustryTopologyRequest{
    pub(crate) fn binding(&self)->crate::transport::SessionBinding{self.binding}
    pub(crate) fn challenge(&self)->crate::transport::IndustryTopologyChallenge{self.challenge}
    pub(crate) fn structural(&self)->&IndustryStructuralRead{&self.current}
    pub(crate) fn clock(&self)->WorldTimeSnapshot{self.clock}
    pub(crate) fn lifetime(&self)->&Arc<()>{&self.lifetime}
    pub(crate) fn same(&self,next:&Self)->bool{
        self.binding==next.binding&&self.challenge==next.challenge&&self.clock==next.clock
            &&Arc::ptr_eq(&self.lifetime,&next.lifetime)&&self.current.same_topology(&next.current)
            &&self.current.source_sequence()==next.current.source_sequence()
            &&self.current.confirmed_frame()==next.current.confirmed_frame()
    }
}
/// Construct only from the actual native original root and collider read,
/// not a bool, optional observation or merely a received Guest ACK.
pub(crate) struct HostIndustryTopologyProof{request:HostIndustryTopologyRequest}
impl HostIndustryTopologyProof{
    pub(crate) fn from_actual_native_read(read:&crate::native_industry_scene::NativeHostIndustryTopologyRead,
        owner:&ExtendedSessionOwner,bridge:&GlobalSessionBridge)->Result<Self,String>{
        let request=owner.pending_industry_topology_native_request(bridge)?.ok_or("actual current Host topology request missing")?;
        if !read.matches(&request){return Err("actual original Host topology read differs from current request".into());}
        Ok(Self{request})
    }
}

pub(crate) struct GuestIndustryTopologyCandidate{
    binding:crate::transport::SessionBinding,challenge:crate::transport::IndustryTopologyChallenge,
    lease:Arc<()>,view:IndustryView,structural:IndustryStructuralRead,
}
impl GuestIndustryTopologyCandidate{
    pub(crate) fn binding(&self)->crate::transport::SessionBinding{self.binding}
    pub(crate) fn challenge(&self)->crate::transport::IndustryTopologyChallenge{self.challenge}
    pub(crate) fn structural(&self)->&IndustryStructuralRead{&self.structural}
    pub(crate) fn view(&self)->&IndustryView{&self.view}
}
pub(crate) struct GuestIndustryTopologyRequest{
    binding:crate::transport::SessionBinding,challenge:crate::transport::IndustryTopologyChallenge,
    current_source:u64,clock:WorldTimeSnapshot,lease:Arc<()>,structural:IndustryStructuralRead,
}
impl GuestIndustryTopologyRequest{
    pub(crate) fn binding(&self)->crate::transport::SessionBinding{self.binding}
    pub(crate) fn challenge(&self)->crate::transport::IndustryTopologyChallenge{self.challenge}
    pub(crate) fn current_source(&self)->u64{self.current_source}
    pub(crate) fn clock(&self)->WorldTimeSnapshot{self.clock}
    pub(crate) fn lease(&self)->&Arc<()>{&self.lease}
    pub(crate) fn structural(&self)->&IndustryStructuralRead{&self.structural}
    pub(crate) fn same(&self,next:&Self)->bool{
        self.binding==next.binding&&self.challenge==next.challenge&&self.current_source==next.current_source
            &&self.clock==next.clock&&Arc::ptr_eq(&self.lease,&next.lease)&&self.structural.same_topology(&next.structural)
            &&self.structural.source_sequence()==next.structural.source_sequence()
            &&self.structural.confirmed_frame()==next.structural.confirmed_frame()
    }
}
/// Receiving Offer is not proof. Construct only from the actual Guest
/// original propagated scene and installed same-body paid obstacle set.
pub(crate) struct GuestIndustryTopologyProof{request:GuestIndustryTopologyRequest}
impl GuestIndustryTopologyProof{
    pub(crate) fn from_actual_native_read(read:&crate::native_industry_scene::NativeGuestIndustryTopologyRead,
        guest:&GuestIndustryTopologyRead,bridge:&GlobalSessionBridge)->Result<Self,String>{
        let request=guest.native_request(bridge).ok_or("actual current Guest topology request missing")?;
        if !read.matches(&request){return Err("actual original Guest topology read differs from current request".into());}
        Ok(Self{request})
    }
}
#[derive(Resource)]
pub(crate) struct GuestIndustryTopologyRead{
    terms:IndustryViewTerms,candidate:Option<GuestIndustryTopologyCandidate>,
}
impl GuestIndustryTopologyRead{
    /// Consume actual reliable Offer only after canonical Frost/time reaches
    /// its captured source/frame. The exact captured rows don't change as
    /// later monotone Frost deltas arrive. No optional V14 lease involved.
    pub(crate) fn sync(&mut self,bridge:&mut GlobalSessionBridge)->Result<(),String>{
        let Some((binding,c,source,clock,lease))=bridge.guest_industry_topology_frontier()else{
            self.candidate=None;return Ok(());
        };
        if self.candidate.as_ref().is_some_and(|p|p.binding!=binding||p.challenge!=c||!Arc::ptr_eq(&p.lease,&lease)){self.candidate=None;}
        let Some(packet)=bridge.take_guest_industry_topology_offer()else{return Ok(());};
        let result=(||->Result<GuestIndustryTopologyCandidate,String>{
            clock.validate(binding.world.profile).map_err(str::to_string)?;
            if self.terms.world()!=binding.world||packet.binding()!=binding||packet.challenge()!=c
                ||source<c.source||clock.confirmed_frame<c.frame{return Err("foreign captured mandatory industry topology proof".into());}
            let view=IndustryView::decode(&self.terms,c.source,c.frame,packet.body())?;
            let structural=view.structural_read()?;
            if structural.revision()!=c.revision||structural.immutable_stamp()!=c.stamp{
                return Err("mandatory industry topology body/challenge mismatch".into());
            }
            Ok(GuestIndustryTopologyCandidate{binding,challenge:c,lease,view,structural})
        })();
        match result{
            Ok(candidate)=>{self.candidate=Some(candidate);Ok(())}
            Err(error)=>{self.candidate=None;let _=bridge.revoke_guest_industry_topology();Err(error)}
        }
    }
    pub(crate) fn candidate(&self,bridge:&GlobalSessionBridge)->Option<&GuestIndustryTopologyCandidate>{
        let p=self.candidate.as_ref()?;let(binding,c,_,_,lease)=bridge.guest_industry_topology_frontier()?;
        (p.binding==binding&&p.challenge==c&&Arc::ptr_eq(&p.lease,&lease)).then_some(p)
    }
    /// Recheck current authenticated source/clock/lease before native proof.
    pub(crate) fn native_request(&self,bridge:&GlobalSessionBridge)->Option<GuestIndustryTopologyRequest>{
        let p=self.candidate(bridge)?;let(binding,challenge,current_source,clock,lease)=bridge.guest_industry_topology_frontier()?;
        Some(GuestIndustryTopologyRequest{binding,challenge,current_source,clock,lease,structural:p.structural.clone()})
    }
    pub(crate) fn acknowledge(&self,bridge:&mut GlobalSessionBridge,proof:GuestIndustryTopologyProof)->Result<bool,String>{
        let current=self.native_request(bridge).ok_or("actual Guest topology native request missing")?;
        if !current.same(&proof.request){return Err("foreign/stale actual Guest topology native proof".into());}
        bridge.ack_guest_industry_topology(current.binding,current.challenge,current.current_source,current.clock,&current.lease)
    }
    pub(crate) fn revoke(&mut self,bridge:&mut GlobalSessionBridge)->Result<bool,String>{
        self.candidate=None;bridge.revoke_guest_industry_topology()
    }
}

/// Native read-only Guest adjunct for V14. Owns exactly one bounded typed
/// prior view (for chronological validation) and an optional lease for
/// displaying it. No mutable World/Industry/Robot/Garage/economy ownership.
#[derive(Resource)]
pub(crate) struct GuestIndustryRead{
    terms:IndustryViewTerms,frontier:Option<IndustryView>,
    visible:Option<(crate::transport::SessionBinding,Arc<()>)>,
}
impl GuestIndustryRead{
    pub(crate) fn sync(&mut self,bridge:&mut GlobalSessionBridge,interested:bool)->Result<(),String>{
        let Some((binding,source,clock,lease))=bridge.guest_industry_frontier()else{
            self.visible=None;return Ok(());
        };
        if binding.world!=self.terms.world(){self.visible=None;return Err("foreign Guest industry world".into());}
        if self.visible.as_ref().is_some_and(|(b,l)|*b!=binding||!Arc::ptr_eq(l,&lease)){
            self.visible=None;
        }
        if !interested{
            self.visible=None;let _=bridge.take_guest_industry_view();return Ok(());
        }
        if let Some(packet)=bridge.take_guest_industry_view(){
            match IndustryView::accept_transport(&self.terms,&packet,binding,source,clock,self.frontier.as_ref()){
                Ok(view)=>{self.frontier=Some(view);self.visible=Some((binding,lease));}
                Err(error)=>{self.visible=None;return Err(error);}
            }
        }
        // Industry can change without a positive Frost delta; request on
        // actual interest even at the same source, bounded in transport.
        bridge.request_guest_industry_view()?;
        Ok(())
    }
    /// True read-only current binding/source and bounded as-of clock frame.
    /// A recovery changes the actual bridge lease even on the same session.
    /// No panel snapshot grants structural collider/placement readiness.
    pub(crate) fn view(&self,bridge:&GlobalSessionBridge)->Option<&IndustryView>{
        let(observed,old_lease)=self.visible.as_ref()?;
        let(binding,source,clock,lease)=bridge.guest_industry_frontier()?;
        self.frontier.as_ref().filter(|v|v.readable_for_lease(*observed,old_lease,binding,&lease,source,clock))
    }
}
/// Only for an explicitly selected capability set WITHOUT industry.
/// Any attempted industry restore through this witness fails closed.
pub(crate) struct NoIndustrySceneWitness;
impl ExtendedSceneWitness for NoIndustrySceneWitness {
    fn confirmed_field(&self,_:GasFieldId,_:DVec3)->bool{false}
    fn confirmed_building(&self,_:&Building,_:Option<DVec3>)->bool{false}
    fn confirmed_robot(&self,_:RobotId,_:RobotKind,_:DVec3)->bool{false}
}

/// Trusted native current local shop/scene check, not a Guest packet or
/// mutable request-supplied position. No default that can buy.
pub(crate) trait NativeJetpackAccess{fn local_jetpack_access(&self,bridge:&GlobalSessionBridge)->bool;}
pub(crate) trait NativeResearchAccess {
    fn local_rank_access(&self,bridge:&GlobalSessionBridge,node:ResearchNode)->bool;
    fn scanner_ready(&self,_bridge:&GlobalSessionBridge)->bool{false}
    fn robot_ready(&self,_bridge:&GlobalSessionBridge)->bool{false}
    fn robot_support_ready(&self,bridge:&GlobalSessionBridge,expected:Option<&FrozenRobotTrackProfile>)->bool{expected.is_none()&&self.robot_ready(bridge)}
}
/// Real native ground/collision/station/consumer witnesses. No blanket true
/// implementation or fake heat/power/receipt path is supplied here.
pub(crate) trait NativeIndustryScene:ExtendedSceneWitness {
    /// A concrete actual current V17 RobotScene proves its original tracked
    /// profile/body/peer/Frost source. No generic legacy scene can grant it.
    fn combined_host_robot_source(&self,_bridge:&GlobalSessionBridge,_expected:&FrozenRobotTrackProfile)->bool{false}
    fn combined_host_robot_work_source(&self,_bridge:&GlobalSessionBridge,_expected:&FrozenRobotTrackProfile)->bool{false}
    /// Real current native candidate placement and actual retired peer body.
    /// Old isolated scene adapters cannot accidentally unlock peer mutation.
    fn topology_mutation_peer_clear(&self,_bridge:&GlobalSessionBridge,_target:crate::global_session_bridge::TopologyMutationTarget)->bool{false}

    fn local_actor_ground(&self,bridge:&GlobalSessionBridge)->Option<DVec3>;
    fn verified_build(&self,ground:DVec3,kind:BuildKind,link:Option<DVec3>)->bool;
    /// Borrow the actual current paid topology and exact canonical Frost,
    /// including both resolved links for a selected generator. No default
    /// legacy callback admits a generator or substitutes an empty topology.
    fn verified_build_links(&self,ground:DVec3,kind:BuildKind,links:BuildLinks,
        _rows:&BTreeMap<BuildingId,Building>,_frost:&FrostSurface)->bool{
        links.legacy().is_some_and(|link|self.verified_build(ground,kind,link))
    }
    fn verified_robot_ground(&self,id:Option<RobotId>,kind:RobotKind,ground:DVec3)->bool;
    fn verified_robot_ground_with_frost(&self,id:Option<RobotId>,kind:RobotKind,ground:DVec3,_frost:&FrostSurface)->bool{self.verified_robot_ground(id,kind,ground)}

    fn local_robot_purchase(&self,bridge:&GlobalSessionBridge,kind:RobotKind,ground:DVec3)->bool;
    fn local_robot_control(&self,bridge:&GlobalSessionBridge,id:RobotId)->bool;
    fn verified_job_route(&self,bridge:&GlobalSessionBridge,id:RobotId,route:&[FrostCell])->bool;
    fn service_requests(&self,bridge:&GlobalSessionBridge,tick:u64,dt:f64)->Result<Vec<ServiceRequest>,String>;
    fn apply_service(&mut self,tick:u64,consumer:ConsumerId,delivered:ServiceNeed)->Result<(),String>;
    fn apply_grant(&mut self,_grant:ConsumedServiceGrant)->Result<InstalledServiceGrant,String>{
        Err("actual storage consumer missing".into())
    }
    fn work_permits(&self,bridge:&GlobalSessionBridge,tick:u64,dt:f64,robots:&BTreeMap<RobotId,Robot>)->Result<Vec<WorkPermit>,String>;
    fn traverse_robot(&self,id:RobotId,kind:RobotKind,from:DVec3,toward:DVec3,seconds:f64)->Option<DVec3>;
    fn traverse_robot_with_frost(&self,id:RobotId,kind:RobotKind,from:DVec3,toward:DVec3,seconds:f64,_frost:&FrostSurface)->Option<DVec3>{self.traverse_robot(id,kind,from,toward,seconds)}

    /// No default under-chassis pulse for the real native scene. An actual
    /// imported Effect anchor and authoritative first ground hit are required.
    fn robot_heat_contact(&self,_id:RobotId,_kind:RobotKind,_from:DVec3,_reached:DVec3,_frost:&FrostSurface)->Option<DVec3>{None}
    fn observe_ground(&mut self,read:&ExternalGroundRead<'_>)->Result<(),String>;
}
struct ResearchLive<'a>{bridge:&'a mut GlobalSessionBridge,ledger:&'a mut SharedExternalLedger,world:WorldIdentity,
    forest:&'a ForestWorldIdentity,mode:AuthorityMode,admission:Option<LocalExternalAdmission>}
impl ResearchAuthority for ResearchLive<'_>{
    fn mode(&self)->AuthorityMode{self.mode}
    fn world_identity(&self)->WorldIdentity{self.world}
    fn forest_identity(&self)->&ForestWorldIdentity{self.forest}
    fn confirmed_frontier(&self)->u64{self.bridge.source_sequence().expect("validated owner")}
    fn available_team_balance(&self)->f64{self.bridge.economy().expect("validated owner").balance()}
    fn authorize_rank_order(&self,order:global_research::OrderId,node:ResearchNode)->bool{
        self.admission.as_ref().is_some_and(|a|self.ledger.permits_rank(a,self.world,order,node))
    }
    fn debit_rank_once(&mut self,quote:RankDebitQuote)->Result<DebitResult,String>{
        let ledger=&mut self.ledger;let admission=&mut self.admission;
        self.bridge.with_extended_wallet(self.world,|wallet|ledger.debit_research(wallet,quote,
            admission.take().ok_or("missing local research admission")?))
    }
    fn confirmed_rank_order(&self,order:PaidRank)->bool{self.ledger.confirmed_rank_order(order)}
    fn confirmed_rank_order_count(&self)->usize{self.ledger.confirmed_rank_order_count()}
}
struct IndustryLive<'a,S>{world:WorldIdentity,forest:&'a ForestWorldIdentity,bridge:&'a mut GlobalSessionBridge,
    ledger:&'a mut SharedExternalLedger,scene:&'a mut S,robot_scene_ready:bool,robot_work_scene_ready:bool,receipts:Option<&'a mut ProgressBatch>,admission:Option<LocalExternalAdmission>}
impl<S> IndustryLive<'_,S>{
    fn settle_denial(&mut self)->Result<(),String>{if let Some(token)=self.admission.take(){self.ledger.cancel_local(token)?;}Ok(())}
}
impl ConsumedLocalGroundOffer for &WorkIntent {
    fn into_ground_terms(self)->(ExternalGroundCause,DVec3,f64,f64){
        let id=self.id();(ExternalGroundCause::Automation{tick:id.tick,robot:id.robot.0,job:id.job.0},self.center(),self.radius_m(),self.budget_m2())
    }
}
impl<S:NativeIndustryScene> IndustryAuthority for IndustryLive<'_,S>{
    fn frozen_world_profile(&self)->Option<&crate::global_save_adapter::GlobalSaveProfile>{Some(self.bridge.profile())}
    fn world_identity(&self)->WorldIdentity{self.world}
    fn forest_identity(&self)->&ForestWorldIdentity{self.forest}
    fn confirmed_frontier(&self)->u64{self.bridge.source_sequence().expect("validated owner")}
    fn frost(&self)->&FrostSurface{self.bridge.surface().expect("validated owner")}
    fn actor_ground(&self,player:u8)->Option<DVec3>{if player==0{self.scene.local_actor_ground(self.bridge)}else{None}}
    fn verified_field(&self,id:GasFieldId,ground:DVec3)->bool{self.scene.confirmed_field(id,ground)}
    fn verified_build(&self,ground:DVec3,kind:BuildKind,link:Option<DVec3>)->bool{self.scene.verified_build(ground,kind,link)}
    fn verified_restored_build(&self,b:&Building,link:Option<DVec3>)->bool{self.scene.confirmed_building(b,link)}
    fn verified_build_links(&self,ground:DVec3,kind:BuildKind,links:BuildLinks,rows:&BTreeMap<BuildingId,Building>)->bool{
        self.bridge.surface().is_some_and(|f|self.scene.verified_build_links(ground,kind,links,rows,f))
    }
    fn verified_restored_build_links(&self,b:&Building,links:BuildLinks,prior:&BTreeMap<BuildingId,Building>)->bool{
        if let Some(link)=links.legacy(){return self.scene.confirmed_building(b,link);}
        self.bridge.surface().is_some_and(|f|self.scene.confirmed_saved_building_links(b,links,prior,f))
    }
    fn verified_robot_ground(&self,id:Option<RobotId>,kind:RobotKind,ground:DVec3)->bool{
        self.bridge.surface().is_some_and(|f|self.scene.verified_robot_ground_with_frost(id,kind,ground,f))
    }
    fn authorized_robot_purchase(&self,player:u8,kind:RobotKind,ground:DVec3)->bool{self.robot_scene_ready&&player==0&&self.scene.local_robot_purchase(self.bridge,kind,ground)}
    fn authorize_robot_control(&self,player:u8,id:RobotId)->bool{self.robot_scene_ready&&player==0&&self.scene.local_robot_control(self.bridge,id)}
    fn verified_job_route(&self,player:u8,id:RobotId,route:&[FrostCell])->bool{self.robot_scene_ready&&player==0&&self.scene.verified_job_route(self.bridge,id,route)}
    fn debit_industry_once(&mut self,quote:IndustryDebitQuote)->Result<(),String>{
        let ledger=&mut self.ledger;let admission=&mut self.admission;
        self.bridge.with_extended_wallet(self.world,|wallet|ledger.debit_industry(wallet,quote,
            admission.take().ok_or("missing local industry admission")?))
    }
    fn confirmed_industry_order(&self,order:PaidIndustryOrder)->bool{self.ledger.confirmed_industry_order(order)}
    fn confirmed_industry_order_count(&self)->usize{self.ledger.confirmed_industry_order_count()}
    fn service_requests(&self,tick:u64,dt:f64)->Result<Vec<ServiceRequest>,String>{
        // One actual selected Fleet cannot also obtain an independent
        // source-credit in a frame with a canonical paid tariff charge.
        if self.ledger.storage_power_enabled()&&self.ledger.paid_charge_at(tick){return Ok(Vec::new());}
        let mut requests=self.scene.service_requests(self.bridge,tick,dt)?;
        if !self.robot_work_scene_ready{requests.retain(|r|!matches!(r.consumer,ConsumerId::Robot(_)));}Ok(requests)
    }
    fn apply_service(&mut self,tick:u64,consumer:ConsumerId,delivered:ServiceNeed)->Result<(),String>{self.scene.apply_service(tick,consumer,delivered)}
    fn apply_service_grant(&mut self,grant:ConsumedServiceGrant)->Result<InstalledServiceGrant,String>{
        if self.bridge.extended_active_frame().is_none_or(|f|f.frame!=grant.tick())||self.ledger.paid_charge_at(grant.tick()){
            return Err("storage power not in actual uncharged owner frame".into());
        }
        self.scene.apply_grant(grant)
    }
    fn work_permits(&self,tick:u64,dt:f64,robots:&BTreeMap<RobotId,Robot>)->Result<Vec<WorkPermit>,String>{
        if !self.robot_work_scene_ready{return Ok(Vec::new());}self.scene.work_permits(self.bridge,tick,dt,robots)
    }
    fn traverse_robot(&self,id:RobotId,kind:RobotKind,from:DVec3,toward:DVec3,seconds:f64)->Option<DVec3>{
        // Borrow exactly the actual current immutable owner surface. The
        // subsequent canonical work intent is settled once by the same bridge.
        if !self.robot_work_scene_ready{return None;}
        self.scene.traverse_robot_with_frost(id,kind,from,toward,seconds,self.bridge.surface()?)
    }
    fn robot_heat_contact(&self,id:RobotId,kind:RobotKind,from:DVec3,reached:DVec3,frost:&FrostSurface)->Option<DVec3>{
        if !self.robot_work_scene_ready{return None;}self.scene.robot_heat_contact(id,kind,from,reached,frost)
    }
    fn apply_robot_work(&mut self,intent:&WorkIntent)->Result<ThawDelta,String>{
        if !self.robot_work_scene_ready{return Err("actual current native robot work source unavailable".into());}
        let frame=self.bridge.extended_active_frame().ok_or("missing confirmed robot frame")?;
        let scene=&mut self.scene;let receipts=&mut self.receipts;
        let receipt=self.bridge.apply_external_ground(self.world,intent,|read|{
            if let Some(batch)=receipts.as_deref_mut(){batch.push_external(frame,&read)?;}
            scene.observe_ground(&read)
        })?;
        if let Some(e)=receipt.authority_fault.as_ref(){return Err(e.clone());}Ok(receipt.into_delta())
    }
}
// Passive local frame view: fresh/capture/display only, no mutations.
struct PassiveOwner<'a>{world:WorldIdentity,forest:&'a ForestWorldIdentity,profile:&'a crate::global_save_adapter::GlobalSaveProfile,mode:AuthorityMode,frontier:u64,
    frost:&'a FrostSurface,economy:&'a ForestEconomy,ledger:&'a SharedExternalLedger,
    clock:FrameClock,receipts:&'a [ObservedReceipt]}
impl IndustryAuthority for PassiveOwner<'_>{
    fn frozen_world_profile(&self)->Option<&crate::global_save_adapter::GlobalSaveProfile>{Some(self.profile)}
    fn world_identity(&self)->WorldIdentity{self.world}
    fn forest_identity(&self)->&ForestWorldIdentity{self.forest}
    fn confirmed_frontier(&self)->u64{self.frontier}
    fn frost(&self)->&FrostSurface{self.frost}
    fn actor_ground(&self,_:u8)->Option<DVec3>{None}
    fn verified_field(&self,_:GasFieldId,_:DVec3)->bool{false}
    fn verified_build(&self,_:DVec3,_:BuildKind,_:Option<DVec3>)->bool{false}
    fn verified_restored_build(&self,_:&Building,_:Option<DVec3>)->bool{false}
    fn verified_robot_ground(&self,_:Option<RobotId>,_:RobotKind,_:DVec3)->bool{false}
    fn authorized_robot_purchase(&self,_:u8,_:RobotKind,_:DVec3)->bool{false}
    fn authorize_robot_control(&self,_:u8,_:RobotId)->bool{false}
    fn verified_job_route(&self,_:u8,_:RobotId,_:&[FrostCell])->bool{false}
    fn debit_industry_once(&mut self,_:IndustryDebitQuote)->Result<(),String>{Err("read-only extended frame".into())}
    fn confirmed_industry_order(&self,order:PaidIndustryOrder)->bool{self.ledger.confirmed_industry_order(order)}
    fn confirmed_industry_order_count(&self)->usize{self.ledger.confirmed_industry_order_count()}
    fn service_requests(&self,_:u64,_:f64)->Result<Vec<ServiceRequest>,String>{Err("read-only extended frame".into())}
    fn apply_service(&mut self,_:u64,_:ConsumerId,_:ServiceNeed)->Result<(),String>{Err("read-only extended frame".into())}
    fn work_permits(&self,_:u64,_:f64,_:&BTreeMap<RobotId,Robot>)->Result<Vec<WorkPermit>,String>{Err("read-only extended frame".into())}
    fn traverse_robot(&self,_:RobotId,_:RobotKind,_:DVec3,_:DVec3,_:f64)->Option<DVec3>{None}
    fn apply_robot_work(&mut self,_:&WorkIntent)->Result<ThawDelta,String>{Err("read-only extended frame".into())}
}
impl ResearchAuthority for PassiveOwner<'_>{
    fn mode(&self)->AuthorityMode{self.mode}
    fn world_identity(&self)->WorldIdentity{self.world}
    fn forest_identity(&self)->&ForestWorldIdentity{self.forest}
    fn confirmed_frontier(&self)->u64{self.frontier}
    fn available_team_balance(&self)->f64{self.economy.balance()}
    fn authorize_rank_order(&self,_:global_research::OrderId,_:ResearchNode)->bool{false}
    fn debit_rank_once(&mut self,_:RankDebitQuote)->Result<DebitResult,String>{Err("read-only extended frame".into())}
    fn confirmed_rank_order(&self,order:PaidRank)->bool{self.ledger.confirmed_rank_order(order)}
    fn confirmed_rank_order_count(&self)->usize{self.ledger.confirmed_rank_order_count()}
}
impl ProgressAuthority for PassiveOwner<'_>{
    fn frost_face_resolution(&self)->u32{self.frost.face_resolution()}
    fn mode(&self)->AuthorityMode{self.mode}
    fn world_identity(&self)->WorldIdentity{self.world}
    fn forest_identity(&self)->&ForestWorldIdentity{self.forest}
    fn frame_clock(&self)->FrameClock{self.clock}
    fn confirmed_source_sequence(&self)->u64{self.frontier}
    fn paid_area_m2(&self)->f64{self.economy.area()}
    fn available_team_balance(&self)->f64{self.economy.balance()}
    fn confirmed_receipt(&self,sequence:u64,delta:&ThawDelta)->Option<ReceiptAttribution>{
        self.receipts.iter().find(|r|r.sequence==sequence&&&r.delta==delta).map(|r|r.info)
    }
}
struct ObservedReceipt{sequence:u64,delta:ThawDelta,info:ReceiptAttribution}
const MAX_PROGRESS_RECEIPTS:usize=512;
// Copy only bounded changed-tile witnesses and only when statistics are
// selected. The actual authoritative receipt itself has already committed;
// hitting the bound fails the observer/owner rather than discarding a row
// and displaying an invented rate. Conservative allocator/Vec overhead.
const MAX_PROGRESS_COPY_BYTES:usize=8*1024*1024;
const ALLOCATION_MARGIN:usize=32;
#[derive(Default)]
struct ProgressBatch{rows:Vec<ObservedReceipt>,copied_bytes:usize}
impl ProgressBatch{
    fn clear(&mut self){self.rows.clear();self.copied_bytes=0;}
    fn receipt_copy_bytes(delta:&ThawDelta)->Option<usize>{
        let rows=delta.changed_tiles.len().checked_mul(std::mem::size_of::<FrostTileSnapshot>()+ALLOCATION_MARGIN)?;
        let base=2usize.checked_mul(std::mem::size_of::<ObservedReceipt>())?.checked_add(ALLOCATION_MARGIN)?.checked_add(rows)?;
        delta.changed_tiles.iter().try_fold(base,|bytes,tile|match &tile.state {
            FrostTileState::Clear=>Some(bytes),FrostTileState::Mixed(values)=>bytes.checked_add(values.len()),
        })
    }
    fn push_external(&mut self,frame:ConfirmedWorldFrame,read:&ExternalGroundRead<'_>)->Result<(),String>{
        let actor=match read.cause{
            ExternalGroundCause::LocalFleet=>StatsActor::Player(0),
            ExternalGroundCause::Automation{tick,..} if tick==frame.frame=>StatsActor::Automation,
            _=>return Err("external ground attribution not in actual frame".into()),
        };
        self.push(frame.frame,read.sequence,read.delta,actor,read.paid_after_m2,read.credited_euros)
    }
    fn push(&mut self,tick:u64,sequence:u64,delta:&ThawDelta,actor:StatsActor,paid_after_m2:f64,credited_euros:f64)->Result<(),String>{
        if self.rows.len()>=MAX_PROGRESS_RECEIPTS||self.rows.last().is_some_and(|r|r.sequence.checked_add(1)!=Some(sequence)){
            return Err("missing or oversized canonical progress receipt batch".into());
        }
        let next=Self::receipt_copy_bytes(delta).and_then(|bytes|self.copied_bytes.checked_add(bytes))
            .filter(|&bytes|bytes<=MAX_PROGRESS_COPY_BYTES).ok_or("actual progress receipt-copy frame budget exhausted")?;
        self.rows.push(ObservedReceipt{sequence,delta:delta.clone(),info:ReceiptAttribution{actor,confirmed_tick:tick,paid_after_m2,credited_euros}});
        self.copied_bytes=next;Ok(())
    }
}
