//! Actual native fieldbook industry boundary. One existing E249 bridge,
//! one external owner, one pending view command, one confirmed frame. No
//! local wallet, frost field, supply clock or optimistic purchase.
use super::*;
use std::time::{Duration, Instant};
use bevy::ecs::system::SystemState;
use cozy_menu::{ForestBookIndustry,ForestIndustryCommand as Command,ForestIndustryOption};
use crate::locale::Language;
use global_extended_owner::{ExtendedSessionOwner,GuestIndustryRead,GuestIndustryTopologyRead,GuestHdCombinedTopologyRead,GuestHdCombinedDynamicRead,NativeResearchAccess,NativeIndustryScene};
use global_research::{ResearchNode,ResearchTrack};
use global_supply::{BuildKind,BuildLinks,BuildingId,GasFieldId};
use native_industry::{NativeSessionIndustry,OfferId,BookAction,Availability,ActionOutcome,OfferTarget};
use native_industry_scene::{IndustryModels,IndustryPresentation,IndustryScene,BuildCandidate,GeneratorBuildCandidate,NetworkIndustryScene};
use native_robots::{RobotModels,RobotPresentation,RobotScene};
use crate::global_extended_checkpoint::robot_contact_plane::{FrozenRobotTrackProfile,VerifiedRobotTrackSource};
use global_automation::{RobotId,RobotKind,RobotActivity};
#[path="forest_session_station_runtime.rs"]
mod station_runtime;

#[derive(Clone,Copy)]
enum Candidate{Building(BuildCandidate),Generator(GeneratorBuildCandidate),Robot{kind:RobotKind,ground:DVec3}}
impl Candidate{fn changes_topology(self,v17:bool)->bool{matches!(self,Self::Building(_)|Self::Generator(_))||v17&&matches!(self,Self::Robot{..})}}
fn building_quote(command:Command)->bool{matches!(command,Command::QuoteStorage|Command::QuoteSolar{..}|Command::QuoteGasTap{..}|Command::QuotePipeline{..}|Command::QuoteGasGenerator{..})}
fn topology_quote(command:Command,v17:bool)->bool{building_quote(command)||v17&&matches!(command,Command::QuoteRobot{..})}
fn topology_locked_label(lang:Language)->&'static str{lang.text("Koop-Topologie gesperrt: Bau erst ohne verbundenen Gast.","Co-op topology locked: build after the guest disconnects.")}

#[derive(Resource)]
struct IndustryInput{home:DVec3,legacy_home:DVec3,combined_world:Option<replica::WorldIdentity>,pending:Option<(replica::WorldIdentity,Command)>,offer:Option<(OfferId,Candidate)>,
    mutation:Option<(OfferId,global_session_bridge::TopologyMutationTarget,Instant)>,
    field_mutation:Option<(GasFieldId,Instant)>}
impl IndustryInput{fn clear(&mut self){self.pending=None;self.offer=None;self.mutation=None;self.field_mutation=None;}}
const TOPOLOGY_ACK_TIMEOUT:Duration=Duration::from_secs(8);
fn cancel_pending_mutation(input:&mut IndustryInput,adapter:&mut NativeSessionIndustry,bridge:&mut GlobalSessionBridge)->Result<(),String>{
    if let Some((id,target,_))=input.mutation.take(){
        // Retire the exact UI click even if network cancellation itself fails;
        // never preserve a stale offer as a fresh no-peer command.
        adapter.cancel_offer(id);input.offer=None;input.pending=None;
        bridge.cancel_topology_mutation(target)?;
    }
    Ok(())
}
/// A single real local button may asynchronously retire the current peer
/// lease. It must not be replayed as a no-peer purchase after disconnect,
/// page close, expiry, changed offer or a different authenticated binding.
fn confirm_topology_ready(input:&mut IndustryInput,adapter:&NativeSessionIndustry,bridge:&mut GlobalSessionBridge,
    serial:u64)->Result<bool,String>{
    use global_session_bridge::MutationProgress;
    let (id,_)=input.offer.filter(|(id,_)|id.serial()==serial).ok_or("Aktuelles Bauangebot fehlt.")?;
    let target=adapter.mutation_target(id).ok_or("Actual exact mutation quote missing")?;
    if let Some((current,expected,deadline))=input.mutation{
        if current!=id||expected!=target||Instant::now()>=deadline{return Err("Koop-Bestaetigung abgelaufen oder Angebot geaendert.".into());}
        return bridge.topology_mutation_progress(target).map(|p|p==MutationProgress::Ready);
    }
    if !bridge.host_industry_topology_locked(){return Ok(true);}
    bridge.begin_topology_mutation(target)?;
    input.mutation=Some((id,target,Instant::now()+TOPOLOGY_ACK_TIMEOUT));
    Ok(false)
}
/// Presentation cache key only. Keep the actual typed read in its sole
/// Guest adjunct; don't allocate/reformat every bounded row at render FPS.
#[derive(Clone,Debug)]
struct PanelLease(std::sync::Arc<()>);
impl PartialEq for PanelLease { fn eq(&self,other:&Self)->bool{std::sync::Arc::ptr_eq(&self.0,&other.0)} }
impl Eq for PanelLease {}
#[derive(Resource,Clone,Copy,Debug,PartialEq,Eq)]
struct PendingGuestPanel{generator:bool,lang:Language}
#[derive(Resource,Clone,Debug,PartialEq,Eq)]
struct GuestIndustryPanelStamp{binding:crate::transport::SessionBinding,lease:PanelLease,world:replica::WorldIdentity,source:u64,frame:u64,lang:Language,
    combined:Option<(crate::transport::SessionBinding,crate::transport::HdCombinedTopologyChallenge,Option<crate::transport::HdCombinedDynamicFrontier>)>}

pub(super) fn home_direction(world:&World)->Result<DVec3,String>{
    let view=world.get_resource::<WorldView>().ok_or("actual forest layout missing")?;
    let mut homes=view.layout.villages().iter().filter(|v|v.is_homebase);
    let home=homes.next().ok_or("actual home anchor missing")?.direction;
    if homes.next().is_some(){return Err("ambiguous actual home anchor".into());}Ok(home)
}
pub(super) fn install(app:&mut App,industry:bool)->Result<(),String>{install_with_robot_tracks(app,industry,None)}
/// Same native industry installation, with an independent explicit verified
/// original-track token only when the future compact Solo selector chose it.
/// No environment inference, migration, or second renderer/robot resource.
pub(super) fn install_with_robot_tracks(app:&mut App,industry:bool,selected:Option<(&Path,VerifiedRobotTrackSource)>)->Result<(),String>{
    if selected.is_some()&&!industry{return Err("selected original robot tracks require actual industry".into());}
    let home=home_direction(app.world())?;
    app.insert_resource(IndustryInput{home,legacy_home:home,combined_world:None,pending:None,offer:None,mutation:None,field_mutation:None})
        .init_resource::<NativeSessionIndustry>().init_resource::<IndustryPresentation>().init_resource::<RobotPresentation>()
        .init_resource::<station_runtime::NativeStationUi>();
    if industry{
        let bank=IndustryModels::load(app.world().resource::<AssetServer>());app.insert_resource(bank);
        let server=app.world().resource::<AssetServer>();
        let watch_robot_sources=selected.is_some();
        let robots=match selected{Some((root,source))=>RobotModels::load_selected(server,root,source)?,None=>RobotModels::load(server)};
        app.insert_resource(robots);
        native_gas::NativeGasSites::install(app.world_mut())?;
        app.add_systems(PreUpdate,(IndustryModels::refresh,native_gas::NativeGasSites::refresh,RobotModels::refresh).chain());
        if watch_robot_sources{app.add_systems(PreUpdate,RobotModels::watch_sources.before(RobotModels::refresh));}
    }
    // One existing native industry owner/presentation. The new systems are
    // inert for every unselected role/profile (including optional V14),
    // but exist even if original industry loading is unexpectedly missing:
    // an actual V15 grant then fails closed before dispatch.
    app.init_resource::<NetworkIndustryScene>()
        .add_systems(Update,topology_before_dispatch.before(native_session_input).before(native_session_dispatch))
        .add_systems(Update,topology_after_close.after(finish_native_extended_frame)
            .before(native_book::book_sync).before(GlobalStreamingRenderSet))
        .add_systems(PostUpdate,topology_after_propagation.after(native_object_scene)
            .after(bevy::transform::TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
    app.add_systems(Update,dispatch.after(native_fleet::dispatch_confirmed).before(finish_native_extended_frame).before(GlobalStreamingRenderSet))
        .add_systems(Update,present_ui.after(dispatch).after(native_book::book_sync))
        // V19 uses the exact current authenticated dynamic presentation
        // only after its existing native scene coordinator has proved it.
        .add_systems(PostUpdate,present_selected_generator_guest.after(native_hd_combined_activation::maintain));
    Ok(())
}
fn topology_selected(world:&World)->bool{world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.industry_topology_selected())}
fn note_topology_error(world:&mut World,error:String){
    if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>(){
        if play.bridge.industry_topology_selected(){play.bridge.note_industry_topology_wire_error(Some(error));}
    }
}
/// Prior propagated observer, before the next physical input/tick. The
/// lower bridge locally closes the live grant (including accepted pending
/// commands) before an attempted reliable revoke enqueue.
fn topology_before_dispatch(world:&mut World){
    if !topology_selected(world){return;}
    match NetworkIndustryScene::recheck_before_dispatch(world){
        Ok(true)=>{},
        Ok(false)=>note_topology_error(world,"Actual original industry topology is being reconfirmed.".into()),
        Err(e)=>note_topology_error(world,e),
    }
}
/// Exactly one canonical owner frame already closed. Work on idle Host
/// offer demand too, without opening a new world-time or industry frame.
fn topology_after_close(world:&mut World){
    if !topology_selected(world){return;}
    let host=world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.role()==SessionRole::Host);
    if host{
        if !world.contains_resource::<ExtendedSessionOwner>(){
            note_topology_error(world,"Actual selected Host industry owner missing.".into());return;
        }
        world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|{
            if play.fatal_visual||play.bridge.fault().is_some()||play.bridge.extended_active_frame().is_some(){return;}
            w.resource_scope(|_,mut owner:Mut<ExtendedSessionOwner>|{let _=owner.sync_industry_topology_offer(&mut play.bridge);});
        });
    }
    if let Err(e)=NetworkIndustryScene::synchronize(world){note_topology_error(world,e);}
}
/// Original model, root/collision and exact actual object-scene proof AFTER
/// propagation, never merely a loaded asset or a read-only V14 snapshot.
fn topology_after_propagation(world:&mut World){
    if !topology_selected(world){return;}
    match NetworkIndustryScene::prove_pending(world){
        Ok(true)=>if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>(){play.bridge.note_industry_topology_wire_error(None);},
        Ok(false)=>{},
        Err(e)=>note_topology_error(world,e),
    }
}
pub(super) fn originals_ready(world:&World)->bool{IndustryModels::ready(world)&&native_gas::NativeGasSites::ready(world)&&RobotModels::ready(world)}
/// Bind the one native industry input/presentation to its *actual* selected
/// original Homebase anchor, not the legacy seeded village. Called as part
/// of installing the still-quarantined combined pair; no world tick or debit.
pub(super) fn bind_combined_home(world:&mut World)->Result<(),String>{
    let (identity,home)={let play=world.resource::<NativeSessionPlay>();let owner=world.resource::<ExtendedSessionOwner>();
        if !owner.combined_station_industry_enabled()||play.bridge.extended_world_identity()!=Some(owner.world_identity()){
            return Err("actual combined industry owner/home binding missing".into());}
        let plan=native_homebase::selected_station_reservation(world,&play.bridge).ok_or("actual combined immutable original home anchor missing")?;
        let home=plan.base().frame.origin.try_normalize().ok_or("actual combined home anchor invalid")?;
        if play.normal_homebase_direction!=Some(home){return Err("actual combined home map/industry anchor differs".into());}
        (owner.world_identity(),home)};
    let mut input=world.resource_mut::<IndustryInput>();
    if input.combined_world.is_some()&&input.combined_world!=Some(identity){return Err("foreign combined industry input binding".into());}
    input.clear();input.home=home;input.combined_world=Some(identity);Ok(())
}
fn current_home_matches(world:&World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,input:&IndustryInput)->bool{
    if !owner.combined_station_industry_enabled(){return input.combined_world.is_none()&&input.home==input.legacy_home;}
    input.combined_world==Some(owner.world_identity())&&play.bridge.extended_world_identity()==input.combined_world
        &&play.normal_homebase_direction==Some(input.home)
        &&native_homebase::selected_station_reservation(world,&play.bridge).is_some_and(|p|p.base().frame.origin.try_normalize()==Some(input.home))
}
pub(super) fn clear(world:&mut World){
    // Close the real mandatory proof/binding before removing its adjunct
    // or the actual session bridge in the existing fieldbook teardown.
    NetworkIndustryScene::clear(world);
    world.remove_resource::<GuestIndustryTopologyRead>();
    station_runtime::clear(world);
    if let Some(mut input)=world.get_resource_mut::<IndustryInput>(){input.clear();input.home=input.legacy_home;input.combined_world=None;}
    if let Some(mut industry)=world.get_resource_mut::<NativeSessionIndustry>(){industry.clear();}
    if world.contains_resource::<IndustryPresentation>(){world.resource_scope(|w,mut p:Mut<IndustryPresentation>|p.clear(w));}
    if world.contains_resource::<RobotPresentation>(){world.resource_scope(|w,mut p:Mut<RobotPresentation>|p.clear(w));}
    if world.contains_resource::<native_gas::NativeGasSites>(){world.resource_scope(|w,mut p:Mut<native_gas::NativeGasSites>|p.clear(w));}
    world.remove_resource::<GuestIndustryRead>();
    world.remove_resource::<PendingGuestPanel>();
    world.remove_resource::<GuestIndustryPanelStamp>();
    world.remove_resource::<ForestBookIndustry>();
}
pub(super) fn queue(world:&mut World,epoch:u64,profile:u64,command:Command)->Result<(),String>{
    if matches!(command,Command::ReadOnly|Command::InspectRank{..}){return Err("Eine Nur-Ansicht-Zeile ist keine Industrieaktion.".into());}
    let state=world.resource::<cozy_menu::FieldState>();
    if state.is_hidden()||state.page!=cozy_menu::Page::Industry{return Err("Industrie-Feldbuch nicht aktiv.".into());}
    let expected=replica::WorldIdentity{epoch,profile};let play=world.get_resource::<NativeSessionPlay>().ok_or("Keine echte Runde.")?;
    let owner=world.get_resource::<ExtendedSessionOwner>().ok_or("Keine erweiterte Autoritaet.")?;
    if play.bridge.role()==SessionRole::Guest||play.bridge.extended_world_identity()!=Some(expected)||owner.world_identity()!=expected
        ||play.fatal_visual||play.bridge.fault().is_some()||owner.fault().is_some()||play.bridge.station_solo_pending()||owner.station_activation_pending(){return Err("Veraltete oder nicht lokale Industrieaktion.".into());}
    if world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return Err("Fahrzeug zuerst verlassen.".into());}
    if !world.get_resource::<IndustryInput>().is_some_and(|input|current_home_matches(world,play,owner,input)){
        return Err("Aktueller Industriebasis-Nachweis fehlt.".into());}
    let locked=play.bridge.host_industry_topology_locked()&&!play.bridge.topology_mutation_quote_allowed();let v17=play.bridge.hd_combined_network_terms().is_some();
    let lang=local_language(world);
    let mut input=world.get_resource_mut::<IndustryInput>().ok_or("Industrie-Feldbuch nicht verbunden.")?;
    if locked&&(topology_quote(command,v17)||matches!(command,Command::ConfirmOffer{serial} if input.offer.is_some_and(|(id,c)|id.serial()==serial&&c.changes_topology(v17)))){
        return Err(topology_locked_label(lang).into());
    }
    if input.pending.is_some()||input.field_mutation.is_some(){return Err("Eine Industrieaktion ist bereits offen.".into());}
    input.pending=Some((expected,command));Ok(())
}
/// Local fieldbook research access, NOT an invented Workshop/Hangar station.
/// The exact actual grounded current actor must be near this frozen basis;
/// the owner separately gates all actual installed rank consumers and quotes.
struct ResearchAccess{identity:Option<replica::WorldIdentity>,source:Option<u64>,allowed:bool,scanner:bool,robots:bool,robot_tracks:Option<FrozenRobotTrackProfile>}
impl ResearchAccess{
    fn current(world:&World,play:&NativeSessionPlay,home:DVec3,owner:Option<&ExtendedSessionOwner>)->Self{
        let bridge=&play.bridge;let position=bridge.runtime().movement().foot_body().normalize();
        // The actual selected stand-alone original Homebase is not the
        // historical seeded village marker. Require its same real current
        // station/base footprint and current cleared local body read.
        let (home,selected_ready)=if play.normal_tree_tag.is_some(){
            let anchor=play.normal_homebase_direction;
            let correct=owner.and_then(|owner|native_homebase::ready_plan_with_owner(world,bridge,owner)).is_some_and(|plan|
                anchor.is_some_and(|d|plan.base().frame.origin.normalize().distance_squared(d)<=1e-20));
            let body_current=world.get_resource::<Pilot>().zip(world.get_resource::<GlobalStreamRender>()).is_some_and(|(pilot,stream)|
                normal_body_current(play,pilot,stream,world.get_resource::<GlobalDecorBridge>(),world.get_resource::<VerifiedOwnerTreeBank>(),
                    world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>(),world.get_resource::<native_fleet::NativeFleetFrame>(),world.get_resource::<fleet::Fleet>(),
                    world.get_resource::<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>(),world.get_resource::<native_fleet::NativeFleetOriginals>()));
            (anchor.unwrap_or(DVec3::ZERO),correct&&body_current&&!bridge.station_solo_pending())
        }else{(home,true)};
        let allowed=selected_ready&&bridge.role()!=SessionRole::Guest&&bridge.runtime().movement().grounded()&&arc(position,home)<=native_industry_scene::INDUSTRY_YARD_M
            && !play.fatal_visual&&play.snow_ready&&play.history_ready&&bridge.fault().is_none()
            && play.object_stamp.is_some()&&bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())==play.object_stamp
            && world.get_resource::<Pilot>().is_some_and(|p|play.object_scene_frame==Some(p.frame))
            && world.get_resource::<WorldView>().is_some_and(|v|v.center.is_some())
            && !world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open());
        let expected=owner.and_then(ExtendedSessionOwner::robot_track_profile);
        Self{identity:bridge.extended_world_identity(),source:bridge.source_sequence(),allowed,scanner:world.get_resource::<native_gas::NativeGasSites>().is_some_and(|g|g.confirms_catalogue(world,bridge.profile().identity())),
            robots:(bridge.role()==SessionRole::Solo||bridge.role()==SessionRole::Host
                &&owner.is_some_and(|o|o.robot_power_enabled())&&bridge.hd_combined_network_terms().is_some()
                &&!bridge.hd_network_quarantined()&&!bridge.topology_mutation_pending())
                &&RobotModels::ready(world)&&RobotModels::matches_support_profile(world,expected),robot_tracks:expected.cloned()}
    }
    fn bound(&self,b:&GlobalSessionBridge)->bool{self.allowed&&self.identity.is_some()&&b.extended_world_identity()==self.identity&&b.source_sequence()==self.source&&b.fault().is_none()}
}
impl NativeResearchAccess for ResearchAccess{
    fn local_rank_access(&self,b:&GlobalSessionBridge,_:ResearchNode)->bool{self.bound(b)}
    fn scanner_ready(&self,b:&GlobalSessionBridge)->bool{self.bound(b)&&self.scanner}
    fn robot_ready(&self,b:&GlobalSessionBridge)->bool{self.bound(b)&&self.robots}
    fn robot_support_ready(&self,b:&GlobalSessionBridge,expected:Option<&FrozenRobotTrackProfile>)->bool{
        self.robot_ready(b)&&self.robot_tracks.as_ref()==expected
    }
}
fn placement_ground(world:&World,play:&NativeSessionPlay,scene:&SceneContactQuery)->Result<DVec3,String>{
    let view=world.resource::<WorldView>();let pilot=world.resource::<Pilot>();
    if play.bridge.role()==SessionRole::Guest||play.fatal_visual||!play.history_ready||!play.snow_ready
        ||play.object_scene_frame!=Some(pilot.frame)||play.object_stamp.is_none()||play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())!=play.object_stamp{
        return Err("Aktueller sichtbarer Bauplatz noch nicht bestaetigt.".into());
    }
    let cam=play.controls.presentation_camera(&play.bridge).ok_or("Keine bestaetigte Baukamera.")?;
    let ray=AimRay::new(pilot.frame.body_to_local(cam.origin_body).as_vec3(),pilot.frame.vector_to_local(cam.forward).as_vec3(),25.).ok_or("Kein gueltiger Bauzielstrahl.")?;
    // Use existing real mesh occlusion and exact canonical radial snow/earth
    // first contact. The menu only asks for a candidate, no invented point.
    let hits=scene.collect(ray).map_err(|_|"Reale Bauziel-Geometrie nicht bereit.")?;
    let occluded=hits.iter().map(|h|f64::from(h.distance_m)).filter(|d|d.is_finite()&&*d>=0.).min_by(f64::total_cmp);
    let frost=play.bridge.surface().ok_or("Kein bestaetigter Frostzustand.")?;
    let hit=global_heat::first_ground_contact(&view.terrain,frost,SNOW_M,cam.origin_body,cam.forward,25.,occluded).ok_or("Auf einen freien Bodenplatz in Basisnaehe zielen.")?;
    view.terrain.ground_position(hit.direction).ok_or("Kein echter Bodenanker am Bauziel.".into())
}
fn placement(world:&World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,kind:BuildKind,scene:&SceneContactQuery)->Result<BuildCandidate,String>{
    let supply=owner.industry().ok_or("Keine echte Versorgung.")?.supply();
    // A selected revealed field uses its exact canonical ground, never a
    // cursor approximation. The owner still verifies actor reach and price.
    let ground=match kind{
        BuildKind::GasGenerator{..}=>return Err("Gasgenerator braucht den echten Bauplatznachweis fuer Gas UND Strom.".into()),
        BuildKind::Gasanschluss{field}=>*supply.revealed_fields().get(&field).ok_or("Bestaetigtes Gasvorkommen fehlt.")?,
        _=>placement_ground(world,play,scene)?,
    };
    let link=match kind{
        BuildKind::Speicher|BuildKind::Gasanschluss{..}=>None,
        BuildKind::Solarzelle{speicher}=>Some(supply.buildings().get(&speicher).filter(|s|s.kind==BuildKind::Speicher).ok_or("Bestaetigter Speicher fehlt.")?.ground),
        BuildKind::Pipeline{from}=>Some(supply.buildings().get(&from).filter(|s|matches!(s.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..})).ok_or("Bestaetigter Gasanschluss fehlt.")?.ground),
        // The historical native candidate has only one link. Never truncate
        // the actual typed Generator{gas_from,storage} to one of its anchors.
        BuildKind::GasGenerator{..}=>return Err("Zwei bestaetigte Generatoranschluesse erforderlich.".into()),
    };
    Ok(BuildCandidate{ground,kind,link})
}
fn generator_selected(play:&NativeSessionPlay,owner:&ExtendedSessionOwner)->bool{
    owner.generator_terms().is_some_and(|expected|native_industry_scene::selected_generator_role_current(play,owner,expected))
}
fn generator_placement(world:&World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,kind:BuildKind,scene:&SceneContactQuery)->Result<GeneratorBuildCandidate,String>{
    if !generator_selected(play,owner)||!matches!(kind,BuildKind::GasGenerator{..}){return Err("Kein ausgewaehlter echter Gasgenerator-Baupfad.".into());}
    let links=owner.industry().ok_or("Keine echte Versorgung.")?.supply().resolved_build_links(kind)?;
    if !matches!(links,BuildLinks::Generator{..}){return Err("Zwei bestaetigte Generatoranschluesse erforderlich.".into());}
    let ground=placement_ground(world,play,scene)?;
    Ok(GeneratorBuildCandidate{ground,kind,links})
}
fn generator_candidate_current(play:&NativeSessionPlay,owner:&ExtendedSessionOwner,c:GeneratorBuildCandidate)->bool{
    generator_selected(play,owner)&&matches!(c.kind,BuildKind::GasGenerator{..})&&matches!(c.links,BuildLinks::Generator{..})
        &&owner.industry().and_then(|i|i.supply().resolved_build_links(c.kind).ok())==Some(c.links)
}
fn current_robots<'a>(world:&'a World,play:&NativeSessionPlay,home:DVec3)->Option<RobotScene<'a>>{
    // The actual local/current V17/V19 peer source is supplied by RobotScene.
    // An occupied vehicle is never replaced by its old parked foot; keep
    // the existing conservative seat/garage block until real body support.
    if world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return None;}
    RobotScene::current(world,play,home)
}
/// Operating an already paid job is distinct from purchasing, assigning,
/// or issuing a new command. E288 work derives exact original deterministic
/// geometry/body/lease from its real owner even when the yard is offscreen.
fn current_working_robots<'a>(world:&'a World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,home:DVec3)->Option<RobotScene<'a>>{
    if owner.robot_power_enabled(){
        if world.get_resource::<fleet::Fleet>().is_some_and(|fleet|fleet.garage_open())
            ||play.bridge.topology_mutation_pending(){return None;}
        let body=native_fleet::NativeFleetBodyRead::current(world,play).ok()?;
        return RobotScene::current_autonomous(world,play,owner,home,body);
    }
    current_robots(world,play,home)
}
fn local_language(world:&World)->Language{world.get_resource::<cozy_menu::ForestBookLanguage>().map_or(Language::De,|l|l.0)}
fn notice(world:&mut World,result:Result<String,String>,purchase:bool){
    let lang=local_language(world);
    let (text,cue)=match result{Ok(s)=>(s,if purchase{global_session_audio::MenuCue::Purchase}else{global_session_audio::MenuCue::Activate}),
        Err(s)=>(if lang==Language::De{s}else{format!("Not confirmed: {s}")},global_session_audio::MenuCue::Reject)};
    if world.resource::<cozy_menu::FieldState>().page==cozy_menu::Page::Industry{
        world.resource_mut::<cozy_menu::FieldState>().present_industry(text);
    }
    native_audio::menu_cue(world,cue);
}
fn handle_command(world:&mut World,play:&mut NativeSessionPlay,owner:&mut ExtendedSessionOwner,adapter:&mut NativeSessionIndustry,
    input:&mut IndustryInput,command:Command,contacts:&mut SystemState<SceneContactQuery>)->Result<(String,bool),String>{
    let lang=local_language(world);
    if world.resource::<cozy_menu::FieldState>().is_hidden()||world.resource::<cozy_menu::FieldState>().page!=cozy_menu::Page::Industry
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return Err(lang.text("Lokaler Feldbuch-Zugang nicht bestaetigt.","Local fieldbook access not confirmed.").into());}
    match command{
        Command::ReadOnly|Command::InspectRank{..}=>Err(lang.text("Nur Ansicht: keine Aktion.","Read only: no action.").into()),
        Command::QuoteStation{..}|Command::ConfirmStation{..}=>Err(lang.text("Originalstation braucht den aktuellen exklusiven Stationsauftrag.","The original station requires its current exclusive order.").into()),
        Command::QuoteStorage|Command::QuoteSolar{..}|Command::QuoteGasTap{..}|Command::QuotePipeline{..}=>{
            let kind=match command{Command::QuoteStorage=>BuildKind::Speicher,Command::QuoteSolar{storage_id}=>BuildKind::Solarzelle{speicher:BuildingId(storage_id)},
                Command::QuoteGasTap{field_id}=>BuildKind::Gasanschluss{field:GasFieldId(field_id)},Command::QuotePipeline{from_id}=>BuildKind::Pipeline{from:BuildingId(from_id)},_=>unreachable!()};
            if let Some((id,_))=input.offer.take(){adapter.cancel_offer(id);}
            let candidate={let scene=contacts.get(world).map_err(|_|"Keine native Bauzielabfrage.")?;placement(world,play,owner,kind,&scene)?};
            let mut scene=IndustryScene::current(world,play,owner,input.home,Some(candidate)).ok_or("Keine echte aktuelle Bauplatzpruefung.")?;
            let offer=adapter.quote_build(&mut play.bridge,owner,&mut scene,kind,candidate.ground)?;
            input.offer=Some((offer.id,Candidate::Building(candidate)));Ok((format!("{}: {} EUR. {}",lang.text("Geprueftes Angebot","Verified offer"),lang.plain_decimal(offer.euros,2),lang.text("Bitte ausdruecklich bestaetigen.","Please confirm explicitly.")),false))
        }
        Command::QuoteGasGenerator{from_id,storage_id}=>{
            let kind=BuildKind::GasGenerator{from:BuildingId(from_id),speicher:BuildingId(storage_id)};
            if let Some((id,_))=input.offer.take(){adapter.cancel_offer(id);}
            let candidate={let scene=contacts.get(world).map_err(|_|"Keine native Generator-Bauzielabfrage.")?;generator_placement(world,play,owner,kind,&scene)?};
            let mut scene=IndustryScene::current_generator(world,play,owner,input.home,candidate).ok_or("Keine echte aktuelle Generator-Zweifachanschlusspruefung.")?;
            let offer=adapter.quote_build(&mut play.bridge,owner,&mut scene,kind,candidate.ground)?;
            input.offer=Some((offer.id,Candidate::Generator(candidate)));Ok((format!("{}: {} EUR. {}",lang.text("Geprueftes Angebot","Verified offer"),lang.plain_decimal(offer.euros,2),lang.text("Bitte ausdruecklich bestaetigen.","Please confirm explicitly.")),false))
        }
        Command::QuoteRobot{large}=>{
            let kind=if large{RobotKind::Large}else{RobotKind::Small};
            if let Some((id,_))=input.offer.take(){adapter.cancel_offer(id);}
            let ground={let scene=contacts.get(world).map_err(|_|"Keine native Roboter-Bauzielabfrage.")?;placement_ground(world,play,&scene)?};
            let robot=current_robots(world,play,input.home).ok_or("Echte lokale Roboter-Szene noch nicht bereit.")?;
            let mut scene=IndustryScene::current(world,play,owner,input.home,None).ok_or("Keine aktuelle Industrie-Szene.")?.with_robots(&play.bridge,owner,Some(robot));
            let offer=adapter.quote_robot(&mut play.bridge,owner,&mut scene,kind,ground)?;
            input.offer=Some((offer.id,Candidate::Robot{kind,ground}));Ok((format!("{}: {} EUR. {}",lang.text("Geprueftes Roboter-Angebot","Verified robot offer"),lang.plain_decimal(offer.euros,2),lang.text("Bitte bestaetigen.","Please confirm.")),false))
        }
        Command::ConfirmOffer{..}|Command::PurchaseRank{..}|Command::AssignRobot{..}|Command::PauseRobot{..}|Command::CancelRobot{..}=>{
            let (action,candidate)=match command {
                Command::ConfirmOffer{serial}=>{let (id,c)=input.offer.take().ok_or("Kein aktuelles Bauangebot.")?;
                    if id.serial()!=serial{input.offer=Some((id,c));return Err("Bauangebot nicht mehr aktuell.".into());}
                    if matches!(c,Candidate::Building(BuildCandidate{kind:BuildKind::GasGenerator{..},..}))
                        ||matches!(c,Candidate::Generator(g) if !generator_candidate_current(play,owner,g)){
                        adapter.cancel_offer(id);return Err("Gasgenerator-Bauangebot braucht den aktuellen echten Zweifachanschluss.".into());
                    }
                    (BookAction::ConfirmOffer(id),Some(c))},
                Command::PurchaseRank{track,rank}=>{let track=ResearchTrack::ALL.get(track as usize).copied().ok_or("Unbekannter Forschungszweig.")?;
                    (BookAction::PurchaseRank(ResearchNode::new(track,rank)),None)},
                Command::AssignRobot{robot_id}=>{
                    let id=RobotId(robot_id);let target={let scene=contacts.get(world).map_err(|_|"Keine native Roboter-Zielabfrage.")?;placement_ground(world,play,&scene)?};
                    let automation=owner.industry().ok_or("Keine echte Robotik.")?.robots();
                    let robot=automation.robots().get(&id).ok_or("Unbekannter bezahlter Roboter.")?;
                    let robot_scene=current_robots(world,play,input.home).ok_or("Kein aktueller lokaler Roboterpfad.")?;
                    let route=robot_scene.make_route(&play.bridge,id,play.bridge.surface().ok_or("Kein echter Frostzustand.")?,target,automation.profile(robot.kind).breite_m)?;
                    (BookAction::AssignRobot{robot:id,route},None)
                },
                Command::PauseRobot{robot_id,paused}=>(BookAction::PauseRobot{robot:RobotId(robot_id),paused},None),
                Command::CancelRobot{robot_id}=>(BookAction::CancelRobot(RobotId(robot_id)),None),_=>unreachable!()};
            let robot_action=matches!(candidate,Some(Candidate::Robot{..}))||matches!(&action,BookAction::AssignRobot{..}|BookAction::PauseRobot{..}|BookAction::CancelRobot(_));
            let rank_action=matches!(&action,BookAction::PurchaseRank(_));
            let fleet_selected=owner.fleet_profile().is_some()&&!owner.paged_robot_research_enabled();
            if rank_action&&fleet_selected&&(!world.contains_resource::<fleet::Fleet>()
                ||!world.get_resource::<native_fleet::NativeFleetFrame>().is_some_and(|gate|gate.is_active(play))){
                return Err("Ausgewaehlte echte Fleet fuer Forschung nicht aktuell angebunden.".into());
            }
            adapter.queue(&play.bridge,owner,action)?;
            let access=ResearchAccess::current(world,play,input.home,Some(owner));
            // Research alone can require mutating the actual selected Fleet
            // (Engineering). Keep Fleet installed for build and robot
            // confirmation: its real parked hull is an occupied envelope.
            let result=if rank_action&&fleet_selected{
                world.resource_scope(|_,mut fleet:Mut<fleet::Fleet>|
                    adapter.dispatch_pending_with_fleet(&mut play.bridge,owner,None,Some(&access),Some(&mut *fleet)))
            }else if rank_action{
                adapter.dispatch_pending_with_fleet(&mut play.bridge,owner,None,Some(&access),None)
            }else{
                let build=match candidate{Some(Candidate::Building(c))=>Some(c),_=>None};
                let bots=if robot_action{current_robots(world,play,input.home).filter(|r|{
                    match candidate{Some(Candidate::Robot{kind,ground})=>r.purchase_access(&play.bridge,kind,ground),_=>true}
                })}else{None};
                let mut scene=match candidate{
                    Some(Candidate::Generator(c))=>IndustryScene::current_generator(world,play,owner,input.home,c),
                    _=>IndustryScene::current(world,play,owner,input.home,build).map(|s|s.with_robots(&play.bridge,owner,bots)),
                };
                adapter.dispatch_pending_with_fleet(&mut play.bridge,owner,scene.as_mut().map(|s|s as &mut dyn global_extended_owner::NativeIndustryScene),Some(&access),None)
            }.ok_or("Kein bestaetigter Industrieauftrag.")?;
            match result.outcome?{
                ActionOutcome::Built(id)=>Ok((format!("{} {} {}",lang.text("Anlage","Facility"),id.0,lang.text("verbindlich gebaut.","construction confirmed.")),true)),
                ActionOutcome::Rank(r)=>{if r.status==global_research::PurchaseStatus::Purchased{Ok((format!("{} {} {}",lang.text("Forschung Rang","Research rank"),r.rank,lang.text("bestaetigt.","confirmed.")),true))}else{Err(format!("{}: {:?}",lang.text("Forschung nicht gekauft","Research not purchased"),r.status))}},
                ActionOutcome::RobotPurchased(id)=>Ok((format!("{} {} {}",lang.text("Roboter","Robot"),id.0,lang.text("verbindlich gekauft.","purchase confirmed.")),true)),
                ActionOutcome::Assigned(id)=>Ok((format!("{} {} {}",lang.text("Arbeitsauftrag","Job"),id.0,lang.text("bestaetigt.","confirmed.")),false)),
                ActionOutcome::Paused=>Ok((lang.text("Roboterbefehl bestaetigt.","Robot command confirmed.").into(),false)),
                ActionOutcome::Cancelled=>Ok((lang.text("Arbeitsauftrag beendet.","Job cancelled.").into(),false))
            }
        }
    }
}
fn tick_actual_industry<'a>(world:&'a World,play:&'a mut NativeSessionPlay,owner:&mut ExtendedSessionOwner,adapter:&mut NativeSessionIndustry,
    home:DVec3,allow_robot_work:bool,wet:Option<&'a mut MeltWetness>,fleet_power:Option<&'a mut fleet::Fleet>,fleet_body:Option<native_fleet::NativeFleetBodyRead>)->Result<(),String>{
    // V19 consumes generator electricity inside the existing E288 actual
    // robot-powered industry owner. Preserve the same RobotScene, work
    // permit, exact seated body and receipt path used by combined Host/Solo.
    // Neither an old V17 marker nor an absent/foreign generator can turn on
    // this source; a mismatched bound owner cannot advance a paid frame.
    if (owner.hd_combined_generator_network_selected()||play.bridge.hd_combined_generator_network_terms().is_some())
        &&!generator_selected(play,owner){return Err("actual selected V19 generator/robot owner source incomplete".into());}
    let working=allow_robot_work&&!play.bridge.topology_mutation_pending()&&owner.industry().is_some_and(|s|s.robots().robots().values().any(|r|r.job().is_some()&&r.activity!=RobotActivity::Paused));
    let robots=if working{
        match (fleet_power.as_deref(),fleet_body){
            // Same pre-scope paid mechanical-body witness for the inverse
            // robot collision check, not an omitted Fleet or synthetic car.
            (Some(fleet),Some(body)) if !fleet.garage_open()&&(!fleet.seated()||(owner.robot_power_enabled()
                &&play.bridge.extended_world_identity()==Some(owner.world_identity())
                &&play.bridge.extended_active_frame().is_some()
                &&fleet.hd_wood_world()==Some(owner.world_identity())&&fleet.wood_pose_key().is_some()
                &&world.get_resource::<native_fleet::NativeFleetFrame>().is_some_and(|gate|gate.is_active(play)&&gate.owns_seat(play,fleet))))
                =>if owner.robot_power_enabled(){RobotScene::current_autonomous(world,play,owner,home,body)}
                    else{RobotScene::current_with_fleet_body(world,play,home,body)},
            (Some(_),_)=>None, // invalid, unproven seat or garage: no robot work permits
            (None,_)=>current_working_robots(world,play,owner,home),
        }
    }else{None};
    let scene=IndustryScene::current(world,play,owner,home,None);
    let scene=match (scene,fleet_power){
        (Some(s),Some(fleet))=>{
            let frame=play.bridge.extended_active_frame().ok_or("actual confirmed storage frame missing")?;
            // The same pending paid native topology gate used for robot
            // movement also protects new HD parked-hull storage demand.
            // Supply itself still ticks; prior Legacy behavior stays intact.
            if !allow_robot_work&&(play.normal_tree_tag.is_some()||fleet.hd_wood_world().is_some()){Some(s)}
            else{Some(s.with_storage_power(play,owner,frame,fleet)?)}
        },(Some(s),None)=>Some(s),(None,_)=>None,
    };
    let stream=world.resource::<GlobalStreamRender>();
    let NativeSessionPlay{bridge,pending,history_ready,scanner_external,..}=play;
    let mut scene=scene.map(|s|s.with_robots(bridge,owner,robots).with_robot_sink(pending,stream,*history_ready,wet,scanner_external));
    adapter.tick_industry(bridge,owner,scene.as_mut().map(|s|s as &mut dyn global_extended_owner::NativeIndustryScene))?;Ok(())
}
/// Isolated live mutable borrow for the single same-frame storage transfer.
/// Legacy/no-storage profile never takes it. The original paid Fleet body
/// is read from the actual still-installed Resource first; robot traversal
/// cannot mistake a scoped-out parked vehicle for empty scene geometry.
fn tick_with_optional_storage(world:&mut World,play:&mut NativeSessionPlay,owner:&mut ExtendedSessionOwner,adapter:&mut NativeSessionIndustry,
    home:DVec3,allow_robot_work:bool,wet:Option<&mut MeltWetness>)->Result<(),String>{
    let eligible=owner.storage_power_enabled()&&native_industry_scene::local_storage_role(play,owner)
        &&world.get_resource::<native_fleet::NativeFleetFrame>().is_some_and(|gate|gate.is_active(play));
    if !eligible{return tick_actual_industry(world,play,owner,adapter,home,allow_robot_work,wet,None,None);}
    let body=match native_fleet::NativeFleetBodyRead::current(world,play){
        Ok(body)=>body,
        Err(_)=>return tick_actual_industry(world,play,owner,adapter,home,false,wet,None,None),
    };
    if !body.matches(&play.bridge){return tick_actual_industry(world,play,owner,adapter,home,false,wet,None,None);}
    world.resource_scope(|world,mut fleet:Mut<fleet::Fleet>|
        tick_actual_industry(world,play,owner,adapter,home,allow_robot_work,wet,Some(&mut *fleet),Some(body)))
}
/// Exclusive actual external-domain dispatch once after Fleet and the main
/// accepted tick. Root's same frame finalizer always runs afterwards.
pub(super) fn dispatch(world:&mut World,contacts:&mut SystemState<SceneContactQuery>){
    if !world.contains_resource::<NativeSessionPlay>()||!world.contains_resource::<ExtendedSessionOwner>(){return;}
    let (valid_binding,quarantine,combined,v17,coherent_pending,faulted)={let play=world.resource::<NativeSessionPlay>();let owner=world.resource::<ExtendedSessionOwner>();
        let v17=play.bridge.hd_combined_network_terms().is_some();
        let pending=owner.station_activation_pending();
        let coherent=if v17{play.bridge.role()==SessionRole::Host&&pending==play.bridge.hd_network_quarantined()}
            else{pending==play.bridge.station_solo_pending()};
        (current_home_matches(world,play,owner,world.resource::<IndustryInput>()),pending,owner.combined_station_industry_enabled(),
            v17,coherent,play.fatal_visual||play.bridge.fault().is_some()||owner.fault().is_some())};
    if !valid_binding||!coherent_pending{let mut play=world.resource_mut::<NativeSessionPlay>();play.fatal_visual=true;play.status="Industrie-Basis/Quarantaene-Bindung ungueltig".into();return;}
    if faulted{
        world.resource_mut::<IndustryInput>().clear();world.resource_mut::<NativeSessionIndustry>().clear();return;
    }
    if quarantine{
        // No command, discovery, robot, kWh transfer, rank or industry
        // frame advances before the same actual combined owner is released.
        // Existing presentation synchronizes only already-paid/restored
        // immutable rows under the loading camera, with no simulation.
        // V17 selects its actual CombinedIndustryScene coordinator. It
        // alone stages and proves the same stationary original rows from
        // the quarantined owner, instead of a second ordinary sync path.
        if combined&&!v17{if let Err(e)=sync_presentations(world){let mut play=world.resource_mut::<NativeSessionPlay>();play.fatal_visual=true;play.status=format!("Industrie-Restore-Darstellung: {e}");}}
        return;
    }
    // The station physical inspection uses the actual installed owner and
    // same canonical frame. Consume only its exact command from this one
    // existing pending slot before ordinary industry owner resource scopes.
    let pending=world.resource::<IndustryInput>().pending;
    let station=pending.filter(|(_,c)|station_runtime::is_command(*c));
    if station.is_some(){world.resource_mut::<IndustryInput>().pending=None;}
    let station_paid=station_runtime::dispatch(world,station,pending.is_some()&&station.is_none());
    world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|{
        world.resource_scope(|world,mut owner:Mut<ExtendedSessionOwner>|{
            world.resource_scope(|world,mut adapter:Mut<NativeSessionIndustry>|{
                world.resource_scope(|world,mut input:Mut<IndustryInput>|{
                    if play.fatal_visual||play.bridge.fault().is_some()||owner.fault().is_some(){input.clear();adapter.clear();return;}
                    let page=world.resource::<cozy_menu::FieldState>();
                    if page.is_hidden()||page.page!=cozy_menu::Page::Industry{
                        if let Err(e)=cancel_pending_mutation(&mut input,&mut adapter,&mut play.bridge){play.status=e;}
                        if let Some((id,_))=input.offer.take(){adapter.cancel_offer(id);}input.pending=None;
                    }
                    // The actual authenticated peer can arrive after a
                    // local quote/click. Cancel the still-unpaid old build
                    // offer and queued quote/confirm before any geometry
                    // or debit. Research/stock and other roles unchanged.
                    if play.bridge.host_industry_topology_locked()&&!play.bridge.topology_mutation_quote_allowed()&&input.mutation.is_none(){
                        let canceled=input.offer.filter(|(_,c)|c.changes_topology(v17)).map(|(id,_)|id);
                        if let Some(id)=canceled{adapter.cancel_offer(id);input.offer=None;}
                        if input.pending.is_some_and(|(_,command)|topology_quote(command,v17)
                            ||matches!(command,Command::ConfirmOffer{serial} if canceled.is_some_and(|id|id.serial()==serial))){
                            input.pending=None;let reason=topology_locked_label(local_language(world));notice(world,Err(reason.into()),false);
                        }
                    }
                    // A new paid original root may still await its presentation
                    // row. Do not let another robot traverse that changed yard
                    // until the immutable paid envelope is installed below.
                    let mut allow_robot_work=!station_paid;
                    if let Some((identity,command))=input.pending.take(){
                        if !station_paid&&play.bridge.extended_world_identity()==Some(identity)&&owner.world_identity()==identity{
                            let confirmed_topology=matches!(command,Command::ConfirmOffer{serial}
                                if input.offer.is_some_and(|(id,c)|id.serial()==serial&&c.changes_topology(v17)));
                            let readiness=if confirmed_topology{
                                let Command::ConfirmOffer{serial}=command else{unreachable!()};
                                confirm_topology_ready(&mut input,&adapter,&mut play.bridge,serial)
                            }else{Ok(true)};
                            match readiness{
                                Ok(false)=>{
                                    // Preserve the exact pending order and its opaque offer
                                    // until actual authenticated native ACK; no debit now.
                                    if input.mutation.is_some_and(|(_,_,deadline)|deadline.saturating_duration_since(Instant::now())>=TOPOLOGY_ACK_TIMEOUT-Duration::from_millis(100)){
                                        let text=local_language(world).text("Koop: warte auf Freigabe des anderen Spielers.","Co-op: waiting for the other player's safe acknowledgement.");
                                        world.resource_mut::<cozy_menu::FieldState>().present_industry(text);
                                    }
                                    input.pending=Some((identity,command));allow_robot_work=false;
                                },
                                Err(e)=>{
                                    if let Err(cancel)=cancel_pending_mutation(&mut input,&mut adapter,&mut play.bridge){play.status=cancel;}
                                    notice(world,Err(e),false);
                                },
                                Ok(true)=>{
                                    let result=handle_command(world,&mut play,&mut owner,&mut adapter,&mut input,command,contacts);
                                    // Owner claims/settles the one actual mutation. If the
                                    // fresh physical/financial check failed before admission,
                                    // drop the still waiting lease without ever paying it.
                                    if let Some((_,target,_))=input.mutation.take(){
                                        if play.bridge.topology_mutation_pending(){
                                            if let Err(e)=play.bridge.cancel_topology_mutation(target){play.fatal_visual=true;play.status=e;return;}
                                        }
                                    }
                                    match result{Ok((text,paid))=>{allow_robot_work=!paid;notice(world,Ok(text),paid)},Err(error)=>notice(world,Err(error),false)}
                                }
                            }
                        }else if let Err(e)=cancel_pending_mutation(&mut input,&mut adapter,&mut play.bridge){play.status=e;}
                    }
                    if owner.industry().is_none()||play.bridge.extended_active_frame().is_none(){return;}
                    // Automatic discovery uses the same exclusive barrier as
                    // a paid topology mutation. Re-read the exact actual gas
                    // site after ACK; never infer a cleared location from an
                    // old hint, and never retry a disconnected old request.
                    use global_session_bridge::{MutationProgress,TopologyMutationTarget as Target};
                    let candidate=if station_paid||input.mutation.is_some()||input.pending.is_some(){None}else{
                        world.get_resource::<native_gas::NativeGasSites>().and_then(|g|g.next_reveal(world,&play,owner.industry().unwrap().supply().revealed_fields()))
                    };
                    let gas=if let Some((id,deadline))=input.field_mutation{
                        let target=Target::RevealField(id.0);
                        match play.bridge.topology_mutation_progress(target){
                            Ok(MutationProgress::Waiting) if Instant::now()<deadline&&candidate.is_some_and(|p|p.id==id)=>{
                                allow_robot_work=false;None
                            },
                            Ok(MutationProgress::Ready) if Instant::now()<deadline&&candidate.is_some_and(|p|p.id==id)=>{
                                allow_robot_work=false;candidate
                            },
                            _=>{
                                if let Err(e)=play.bridge.cancel_topology_mutation(target){play.fatal_visual=true;play.status=e;return;}
                                input.field_mutation=None;None
                            }
                        }
                    }else if play.bridge.host_industry_topology_locked(){
                        if input.offer.is_none()&&!play.bridge.topology_mutation_pending()&&play.bridge.topology_mutation_quote_allowed(){
                            if let Some(proof)=candidate{
                                // Preflight the actual current combined Station reservation
                                // and original gas root; still repeat all checks after ACK.
                                let physical=IndustryScene::current(world,&play,&owner,input.home,None)
                                    .is_some_and(|scene|scene.with_gas(&play.bridge,proof).is_ok());
                                if physical&&play.bridge.begin_topology_mutation(Target::RevealField(proof.id.0)).is_ok(){
                                    input.field_mutation=Some((proof.id,Instant::now()+TOPOLOGY_ACK_TIMEOUT));allow_robot_work=false;
                                }
                            }
                        }
                        None
                    }else{candidate};
                    if let Some(proof)=gas{
                        let attempted=IndustryScene::current(world,&play,&owner,input.home,None)
                            .ok_or("current gas scene unavailable".to_string())
                            .and_then(|scene|scene.with_gas(&play.bridge,proof))
                            .and_then(|mut scene|adapter.confirmed_field_discovery(&mut play.bridge,&mut owner,&mut scene,proof.id,proof.ground));
                        let was_pending=input.field_mutation.take().is_some();
                        if was_pending&&play.bridge.topology_mutation_pending(){
                            if let Err(e)=play.bridge.cancel_topology_mutation(Target::RevealField(proof.id.0)){
                                play.fatal_visual=true;play.status=e;return;
                            }
                        }
                        match attempted{
                            Ok(())=>{
                                if v17{allow_robot_work=false;}
                                play.status=local_language(world).text("Gasvorkommen bestaetigt freigelegt.","Gas deposit uncovered and confirmed.").into();
                            },
                            Err(e) if was_pending=>{play.status=format!("Koop-Gasnachweis: {e}");},
                            Err(e) if e=="current gas scene unavailable"=>{}, // historical wait, no false proof
                            Err(e)=>{play.fatal_visual=true;play.status=format!("Gasnachweis: {e}");return;}
                        }
                    }
                    // A successful original Station payment changed
                    // physical support. Run no further dynamic consumer or
                    // work in that frame. The actual existing stationary
                    // supply/industry frontier MUST still advance once:
                    // finish_confirmed_frame rejects an omitted industry
                    // tick. No extra daylight clock or dummy receipt.
                    let result=if station_paid{
                        tick_actual_industry(world,&mut play,&mut owner,&mut adapter,input.home,false,None,None,None)
                    }else if world.contains_resource::<MeltWetness>(){
                        world.resource_scope(|w,mut wet:Mut<MeltWetness>|tick_with_optional_storage(w,&mut play,&mut owner,&mut adapter,input.home,allow_robot_work,Some(&mut *wet)))
                    }else{tick_with_optional_storage(world,&mut play,&mut owner,&mut adapter,input.home,allow_robot_work,None)};
                    if let Err(e)=result {play.fatal_visual=true;play.status=format!("Industrie-Rahmen: {e}");}
                });
            });
        });
    });
    if let Err(e)=sync_presentations(world){if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>(){play.fatal_visual=true;play.status=format!("Industrie-Darstellung: {e}");}}
}
/// Same canonical paid rows, no separate saved owner. Called before a new
/// native lifetime is exposed, and after actual confirmed Industry dispatch.
pub(super) fn sync_presentations(world:&mut World)->Result<(),String>{
    if !world.contains_resource::<ExtendedSessionOwner>()||!world.contains_resource::<IndustryInput>(){return Ok(());}
    let input=world.resource::<IndustryInput>();let play=world.resource::<NativeSessionPlay>();let owner=world.resource::<ExtendedSessionOwner>();
    if !current_home_matches(world,play,owner,input){return Err("actual native industry home binding differs".into());}
    let home=input.home;let p=world.resource::<Pilot>();let (frame,observer)=(p.frame,p.dir);
    world.resource_scope(|world,play:Mut<NativeSessionPlay>|{
        let frost=play.bridge.surface().ok_or("actual confirmed surface unavailable")?;
        world.resource_scope(|world,owner:Mut<ExtendedSessionOwner>|{
            let Some(industry)=owner.industry() else{return Ok(());};let supply=industry.supply();
            if play.bridge.hd_combined_network_terms().is_none(){
                world.resource_scope(|w,mut presentation:Mut<IndustryPresentation>|match owner.generator_terms(){
                    Some(terms)=>presentation.sync_selected_generator(w,&play,&owner,home,frame,terms),
                    None=>presentation.sync(w,home,frame,supply.buildings()),
                })?;
                world.resource_scope(|w,mut gas:Mut<native_gas::NativeGasSites>|gas.sync(w,frame,observer,supply.revealed_fields(),supply.buildings()))?;
            }
            // V17/V19 stationary field/building roots and their real obstacle
            // overlay are synchronized exclusively by CombinedIndustryScene.
            // Keep the existing actual robot presentation owner, without
            // synthesizing any paid robot, work or peer authority.
            world.resource_scope(|w,mut robot:Mut<RobotPresentation>|robot.sync(w,frame,frost,industry.robots().robots()))
        })
    })
}
fn availability(a:&Availability,lang:Language)->String{match a{Availability::Ready=>lang.text("Verfuegbar","Available").into(),Availability::Disabled(reason)=>reason.label(lang)}}
fn build_title(kind:BuildKind,lang:Language)->String{match kind{
    BuildKind::Speicher=>lang.text("Speicher","Storage").into(),
    BuildKind::Solarzelle{speicher}=>format!("{} {}",lang.text("Solarzelle an Speicher","Solar panel for storage"),speicher.0),
    BuildKind::Gasanschluss{field}=>format!("{} {}",lang.text("Gasanschluss","Gas connection"),field.0),
    BuildKind::Pipeline{from}=>format!("{} {}",lang.text("Leitung ab","Pipeline from"),from.0),
    BuildKind::GasGenerator{from,speicher}=>format!("{} {} -> {} {}",lang.text("Gasgenerator ab","Gas generator from"),from.0,lang.text("Speicher","storage"),speicher.0)}}
fn activity_name(activity:RobotActivity,lang:Language)->&'static str{match activity{
    RobotActivity::Idle=>lang.text("Bereit","Ready"),RobotActivity::Paused=>lang.text("Pausiert","Paused"),
    RobotActivity::WaitingSupply=>lang.text("Wartet auf Einsatzfreigabe","Waiting for work clearance"),
    RobotActivity::Blocked=>lang.text("Weg blockiert","Path blocked"),RobotActivity::Travelling=>lang.text("Faehrt zum Ziel","Travelling"),
    RobotActivity::Working=>lang.text("Arbeitet","Working"),RobotActivity::Complete=>lang.text("Abgeschlossen","Complete")}}
fn research_track_name(track:ResearchTrack,lang:Language)->&'static str{match track{
    ResearchTrack::Thermodynamics=>lang.text("Thermodynamik","Thermodynamics"),ResearchTrack::Geology=>lang.text("Geologie","Geology"),
    ResearchTrack::Engineering=>lang.text("Maschinenbau","Engineering"),ResearchTrack::Robotics=>lang.text("Robotik","Robotics"),
    ResearchTrack::Plasma=>lang.text("Plasmatechnologie","Plasma technology")}}
/// Existing confirmed rank read and actual quote. The graph comes from
/// the canonical research function, not a second UI progression table.
fn research_card_detail(r:&native_industry::RankRead,robot_efficiency:bool,lang:Language)->String{
    let t=|de:&'static str,en:&'static str|lang.text(de,en);
    let Some(q)=r.quote.as_ref()else{return t("Kein Angebot.","No offer.").to_owned();};
    let mut detail=q.price.map_or_else(||t("Kein Preis","No price").into(),|p|format!("{} EUR",lang.plain_decimal(p,2)));
    if let Some(next)=q.target_factor.filter(|v|v.is_finite()&&*v>=q.current_factor&&q.current_factor>=1.){
        if r.effect_installed{
            if r.node.track==ResearchTrack::Engineering&&robot_efficiency{
                let gain=(1.-q.current_factor/next)*100.;
                detail.push_str(&format!(" | {} −{} % kWh",t("Roboter","Robots"),lang.plain_decimal(gain,1)));
            }else{
                let effect=match r.node.track{
                    ResearchTrack::Thermodynamics=>t("Wärme","Heat"),
                    ResearchTrack::Geology=>t("Scanner","Scanner"),
                    ResearchTrack::Engineering=>t("Profil","Profile"),
                    ResearchTrack::Robotics=>t("Route","Route"),
                    ResearchTrack::Plasma=>t("Plasma","Plasma"),
                };
                detail.push_str(&format!(" | {effect} ×{} → ×{}",lang.plain_decimal(q.current_factor,2),lang.plain_decimal(next,2)));
            }
        }else{
            // A frozen theoretical target isn't a live installed consumer.
            detail.push_str(&format!(" | {}",t("Effekt nicht aktiv","Effect not active")));
        }
    }
    let linked=global_research::prerequisites(r.node).unwrap_or_default();
    let dependencies=linked.iter().filter(|n|n.track!=r.node.track).map(|n|{
        let name=research_track_name(n.track,lang);
        if q.missing.contains(n){format!("{name} {} ({})",n.level,t("fehlt","missing"))}
        else{format!("{name} {}",n.level)}
    }).collect::<Vec<_>>();
    if !dependencies.is_empty(){
        detail.push_str(&format!("\n{} {}",t("Benötigt:","Requires:"),dependencies.join(" · ")));
    }
    detail
}
fn read_ui(world:&World)->Option<ForestBookIndustry>{
    let state=world.get_resource::<cozy_menu::FieldState>()?;
    if state.is_hidden()||state.page!=cozy_menu::Page::Industry{return None;}
    let lang=local_language(world);let t=|de:&'static str,en:&'static str|lang.text(de,en);
    let Some(input)=world.get_resource::<IndustryInput>() else{return Some(ForestBookIndustry{world:None,summary:t("Nur im expliziten erweiterten Spielstand verfuegbar.","Only available in an explicit extended save.").into(),options:vec![]});};
    let play=world.get_resource::<NativeSessionPlay>();let owner=world.get_resource::<ExtendedSessionOwner>();
    if play.zip(owner).is_some_and(|(p,o)|!current_home_matches(world,p,o,input)||o.station_activation_pending()){
        return Some(ForestBookIndustry{world:None,summary:t("Industriebasis wird bestaetigt.","Confirming industrial base.").into(),options:vec![]});}
    let scene=play.zip(owner).and_then(|(p,o)|IndustryScene::current(world,p,o,input.home,None).map(|s|
        if p.bridge.hd_combined_network_terms().is_some(){s.with_robots(&p.bridge,o,current_robots(world,p,input.home))}else{s}));
    let access=play.map(|p|ResearchAccess::current(world,p,input.home,owner));
    let data=world.get_resource::<NativeSessionIndustry>()?.snapshot(play.map(|p|&p.bridge),owner,world.get_resource::<WorldView>().map(|v|v.layout.as_ref()),
        scene.as_ref().map(|s|s as &dyn global_extended_owner::NativeIndustryScene),access.as_ref().map(|s|s as &dyn NativeResearchAccess));
    let Some(stamp)=data.stamp else{return Some(ForestBookIndustry{world:None,summary:availability(&data.supply.access,lang),options:vec![]});};
    let storage_count=data.supply.buildings.iter().filter(|b|b.stored_kwh.is_some()).count();
    let stored:f64=data.supply.buildings.iter().filter_map(|b|b.stored_kwh).sum();
    let stock_line=format!("{} {}: {} kWh | Gas {}",storage_count,t("Speicher","Storage units"),lang.plain_decimal(stored,2),data.supply.fields.len());
    let mut summary=format!("{} EUR | {} {}\n{}",lang.plain_decimal(data.confirmed_wallet_euros?,2),data.supply.buildings.len(),t("Anlagen","Facilities"),stock_line);
    let scanner=if let (Some(p),Some(o))=(play,owner){
        o.actual_gas_scanner_range(&p.bridge).ok().map(|range|{
            let result=world.get_resource::<native_gas::NativeGasSites>().zip(o.industry()).map(|(g,industry)|
                g.scanner_hint(world,p,range,industry.supply().revealed_fields()));
            match result{Some(Ok(Some((distance,bearing))))=>format!("Scanner: {} m {}",lang.plain_decimal(distance,1),bearing.label(lang)),
                Some(Ok(None))=>t("Scanner: kein Signal","Scanner: no signal").into(),_=>t("Scanner nicht bestaetigt","Scanner not confirmed").into()}
        })
    }else{None};
    let actual_charge=data.supply.flow.as_ref().and_then(|f|f.installed_power.iter().find_map(|r|{
        let global_supply::ConsumerId::Vehicle(tier)=r.consumer else{return None;};
        let wh=r.installed_kwh*1000.;let amount=if wh<0.01{format!("<{} Wh",lang.plain_decimal(0.01,2))}else{format!("{} Wh",lang.plain_decimal(wh,2))};
        Some(format!("{} {} -> {} {}: +{}",t("Speicher","Storage"),r.source.0,t("Fzg.","Vehicle"),tier+1,amount))
    }));
    // E288: delivered robot energy is consumed for this exact work/drive
    // frame. It is not a vehicle charging event or an invented reserve.
    let actual_robot_power = data.supply.flow.as_ref().and_then(|f| {
        let mut count=0usize; let mut wh=0.0;
        for r in &f.installed_power {
            if matches!(r.consumer,global_supply::ConsumerId::Robot(_)) {
                count+=1; wh+=r.installed_kwh*1000.0;
            }
        }
        (count>0 && wh.is_finite() && wh>0.0).then(|| {
            let amount=if wh<0.01{format!("<{}",lang.plain_decimal(0.01,2))}else{lang.plain_decimal(wh,2)};
            format!("{}: {} / {} Wh",t("Roboterstrom","Robot power"),count,amount)
        })
    });
    // An actual paid generator row is topology, not a confirmed delivery.
    let gas_status=if data.supply.buildings.iter().any(|b|matches!(b.kind,BuildKind::GasGenerator{..})){
        t("Gasgenerator: aktueller Fluss nicht bestaetigt","Gas generator: current flow unconfirmed")
    }else{t("Gasnetz: kein Gasverbraucher","Gas network: no consumer")};
    let generator_selected=play.zip(owner).is_some_and(|(p,o)|generator_selected(p,o));
    let actual_generator=data.supply.flow.as_ref().filter(|f|!f.generator_flow.is_empty()).map(|f|{
        let wh=f.generator_flow.iter().map(|r|r.installed_kwh*1000.).sum::<f64>();
        let litres=f.generator_flow.iter().map(|r|r.consumed_l).sum::<f64>();
        let amount=|value:f64|if value<0.01{format!("<{}",lang.plain_decimal(0.01,2))}else{lang.plain_decimal(value,2)};
        format!("{}: +{} Wh / {} L",t("Generator","Generator"),amount(wh),amount(litres))
    });
    let detail_line=actual_robot_power.as_deref().or(actual_generator.as_deref()).or(actual_charge.as_deref()).or(scanner.as_deref()).unwrap_or(gas_status);
    summary.push('\n');summary.push_str(detail_line);
    let mut options=Vec::new();
    let selected_station=owner.is_some_and(|o|o.station_selection().is_some());
    let combined=owner.is_some_and(|o|o.combined_station_industry_enabled());
    if selected_station{if let Some((station_summary,station_options))=station_runtime::options(world){
        if combined{
            // Same actual station tier PLUS storage/actual flow or scanner,
            // within the existing three compact header rows.
            summary=format!("{}\n{}\n{}",station_summary.lines().next().unwrap_or(t("Station nicht bestaetigt","Station not confirmed")),stock_line,detail_line);
        }else{summary=station_summary;}
        options.extend(station_options);}}
    let topology_locked=play.is_some_and(|p|p.bridge.host_industry_topology_locked()&&!p.bridge.topology_mutation_quote_allowed());
    // Both combined network selections share the existing physical-topology
    // lock. Only the exact new selected generator role gets V19 presentation.
    let v17=play.is_some_and(|p|p.bridge.hd_combined_network_terms().is_some());
    let v19=generator_selected&&play.is_some_and(|p|p.bridge.role()==SessionRole::Host&&p.bridge.hd_combined_generator_network_terms().is_some());
    if v19&&actual_robot_power.is_some(){
        // The compact summary prioritizes actual robot demand. Do not hide
        // simultaneous accepted generator delivery (or infer a flow from a
        // paid building). Guest still has only its authenticated read-only rows.
        if let Some(line)=actual_generator.as_ref(){
            options.push(ForestIndustryOption{title:t("Gasgenerator: aktueller Fluss","Gas generator: current flow").into(),
                detail:line.clone(),availability:t("Bestaetigte Lieferung in diesem Rahmen","Confirmed delivery this frame").into(),
                enabled:false,command:Command::ReadOnly});
        }
    }
    let generator_unavailable=t("Echter Bauplatz- und Zweifachanschluss-Nachweis fehlt","Actual placement and dual-connection proof unavailable");
    if generator_selected&&!data.supply.build_targets.iter().any(|k|matches!(k,BuildKind::GasGenerator{..})){
        options.push(ForestIndustryOption{title:t("Gasgenerator","Gas generator").into(),
            detail:t("Nahe bezahlte Gasquelle und Speicher erforderlich.","Nearby paid gas connection and storage required.").into(),
            availability:if topology_locked{topology_locked_label(lang).into()}else{generator_unavailable.into()},enabled:false,command:Command::ReadOnly});
    }
    for &kind in &data.supply.build_targets{let (command,detail)=match kind{
        BuildKind::Speicher=>(Command::QuoteStorage,if owner.is_some_and(|o|o.robot_power_enabled()){
            t("Freien Boden anvisieren; liefert Betriebsstrom fuer Roboter.","Aim at clear ground; supplies operating power to robots.")}
            else if owner.is_some_and(|o|o.storage_power_enabled()){
            t("Freien Boden anvisieren; versorgt spaeter geparkte Fahrzeuge.","Aim at clear ground; later supplies parked vehicles.")}
            else{t("Auf freien Bodenplatz zielen; echtes Angebot pruefen.","Aim at clear ground; review the actual offer.")}),
        BuildKind::Solarzelle{speicher}=>(Command::QuoteSolar{storage_id:speicher.0},t("Auf freien Bodenplatz zielen; Solarkabel wird geprueft.","Aim at clear ground; solar cable will be checked.")),
        BuildKind::Gasanschluss{field}=>(Command::QuoteGasTap{field_id:field.0},t("Freigelegtes Gasfeld auswaehlen; echte Bodenpruefung.","Select uncovered gas field; actual ground check.")),
        BuildKind::Pipeline{from}=>(Command::QuotePipeline{from_id:from.0},t("Auf freien Bodenplatz zielen; physische Rohrstrecke pruefen.","Aim at clear ground; physical pipe route check.")),
        BuildKind::GasGenerator{from,speicher} if generator_selected=>(Command::QuoteGasGenerator{from_id:from.0,storage_id:speicher.0},
            t("Freien Boden anvisieren; Gasrohr UND Stromkabel pruefen.","Aim at clear ground; verify gas pipe AND power cable.")),
        BuildKind::GasGenerator{..}=>(Command::ReadOnly,generator_unavailable),
    };
        let selectable=command!=Command::ReadOnly;
        options.push(ForestIndustryOption{title:build_title(kind,lang),detail:detail.into(),
            availability:if !selectable{generator_unavailable.into()}else if topology_locked{topology_locked_label(lang).into()}else{availability(&data.supply.access,lang)},
            enabled:selectable&&!topology_locked&&data.supply.access.enabled()&&input.pending.is_none(),command});
    }
    let combined_robot_current=play.zip(owner).zip(scene.as_ref()).is_some_and(|((p,o),s)|o.robot_track_profile().is_some_and(|expected|
        s.combined_host_robot_source(&p.bridge,expected)));
    let robots_available=(play.is_some_and(|p|p.bridge.role()==SessionRole::Solo&&RobotModels::ready(world))
        ||v17&&combined_robot_current&&!topology_locked)&&data.robotics.access.enabled();
    for (large,title) in [(false,t("Kleiner Roboter","Small robot")),(true,t("Grosser Roboter","Large robot"))].into_iter().filter(|_|!selected_station||combined){
        options.push(ForestIndustryOption{title:title.into(),detail:t("Auf einen freien Bodenplatz zielen; echtes Angebot pruefen.","Aim at clear ground; review the actual offer.").into(),
            availability:if robots_available{availability(&data.robotics.access,lang)}else if v17&&topology_locked{topology_locked_label(lang).into()}
                else if v17{t("Aktueller originaler Roboter-Nachweis fehlt","Current original robot proof unavailable").into()}
                else{t("Nur echter Solo-Roboterbetrieb","Actual Solo robot operation only").into()},enabled:robots_available&&input.pending.is_none(),command:Command::QuoteRobot{large}});
    }
    for robot in data.robotics.robots.iter(){
        let enabled=(!v17||combined_robot_current)&&(!v19||robot.control.enabled())
            &&play.is_some_and(|p|RobotPresentation::control_available(world,p,robot.id))&&input.pending.is_none();
        let access_label=if enabled{t("Bestaetigter lokaler Zugang","Confirmed local access")}else{t("Roboter nicht aktuell lokal erreichbar","Robot not currently locally reachable")};
        let robot_name=t("Roboter","Robot");
        options.push(ForestIndustryOption{title:format!("{robot_name} {}: {}",robot.id.0,t("neuer Auftrag","new job")),
            detail:format!("{} | {}",activity_name(robot.activity,lang),t("Neues verschneites Ziel anvisieren","Aim at a new snowy target")),availability:access_label.into(),enabled,command:Command::AssignRobot{robot_id:robot.id.0}});
        if robot.job.is_some(){let paused=robot.activity!=RobotActivity::Paused;
            options.push(ForestIndustryOption{title:format!("{robot_name} {}: {}",robot.id.0,if paused{t("Pause","Pause")}else{t("Fortsetzen","Resume")}),detail:t("Tatsaechlichen Arbeitsauftrag steuern.","Control the actual job.").into(),availability:access_label.into(),enabled,command:Command::PauseRobot{robot_id:robot.id.0,paused}});
            options.push(ForestIndustryOption{title:format!("{robot_name} {}: {}",robot.id.0,t("Auftrag beenden","cancel job")),detail:t("Roboter bleibt bezahlt und vorhanden.","The robot remains paid and present.").into(),availability:access_label.into(),enabled,command:Command::CancelRobot{robot_id:robot.id.0}});
        }
    }
    if let Some(offer)=data.offer.filter(|o|input.offer.is_some_and(|(id,c)|id==o.id&&match o.target{
        OfferTarget::Build{kind:kind@BuildKind::GasGenerator{..},ground,..}=>generator_selected
            &&matches!(c,Candidate::Generator(g) if g.kind==kind&&g.ground==ground),
        _=>!matches!(c,Candidate::Generator(_)),
    })){
        let title=match offer.target{OfferTarget::Build{kind,..}=>build_title(kind,lang),OfferTarget::Robot(quote)=>if quote.kind==RobotKind::Large{t("Grosser Roboter","Large robot").into()}else{t("Kleiner Roboter","Small robot").into()}};
        let title=if lang==Language::De{format!("{title} bestaetigen")}else{format!("Confirm {title}")};
        let build_locked=topology_locked&&(matches!(&offer.target,OfferTarget::Build{..})||v17&&matches!(&offer.target,OfferTarget::Robot(_)));
        options.push(ForestIndustryOption{title,detail:format!("{}: {} EUR",t("Bestaetigtes Angebot","Confirmed offer"),lang.plain_decimal(offer.euros,2)),
            availability:if build_locked{topology_locked_label(lang).into()}else{availability(&offer.access,lang)},
            enabled:!build_locked&&(!v17||!matches!(&offer.target,OfferTarget::Robot(_))||combined_robot_current)&&offer.access.enabled()&&input.pending.is_none(),command:Command::ConfirmOffer{serial:offer.id.serial()}});
    }
    let robot_efficiency=owner.is_some_and(|o|o.paged_robot_research_enabled());
    for r in data.research.ranks.iter().filter(|r|r.node.level==r.confirmed_rank+1){
        options.push(ForestIndustryOption{
            title:format!("{} • {} {} → {}",research_track_name(r.node.track,lang),t("Rang","rank"),r.confirmed_rank,r.node.level),
            detail:research_card_detail(r,robot_efficiency,lang),availability:availability(&r.access,lang),
            enabled:r.access.enabled()&&input.pending.is_none(),command:Command::PurchaseRank{track:r.node.track as u8,rank:r.node.level}});
    }
    // A fully researched track is still visible as an actual purchased
    // summary. Do not invent a next node or make the summary actionable.
    for track in ResearchTrack::ALL{
        let Some(last)=data.research.ranks.iter().filter(|r|r.node.track==track).max_by_key(|r|r.node.level)else{continue;};
        if last.confirmed_rank!=0&&last.confirmed_rank==last.node.level{
            options.push(ForestIndustryOption{
                title:format!("{} • {} {}",research_track_name(track,lang),t("Rang","rank"),last.confirmed_rank),
                detail:t("Alle vorhandenen Ränge freigeschaltet.","All available ranks unlocked.").into(),
                availability:if last.effect_installed{t("Bestätigt / erworben","Confirmed / owned").into()}else{t("Effekt nicht aktiv","Effect not active").into()},
                enabled:false,command:Command::InspectRank{track:track as u8,rank:last.confirmed_rank},
            });
        }
    }
    Some(ForestBookIndustry{world:Some((stamp.world.epoch,stamp.world.profile)),summary,options})
}
fn set_ui(world:&mut World,value:Option<ForestBookIndustry>){
    world.remove_resource::<PendingGuestPanel>();
    match value{Some(v)=>{if let Some(mut old)=world.get_resource_mut::<ForestBookIndustry>(){old.set_if_neq(v);}else{world.insert_resource(v);}},
        None=>{world.remove_resource::<ForestBookIndustry>();}}
}
fn guest_read_row(title:String,detail:String,availability:String)->ForestIndustryOption{
    ForestIndustryOption{title,detail,availability,enabled:false,command:Command::ReadOnly}
}
fn guest_industry_ui(view:&global_industry_state::IndustryView,lang:Language)->ForestBookIndustry{
    let t=|de:&'static str,en:&'static str|lang.text(de,en);
    let read_only=t("Host-bestaetigt / nur Ansicht","Host confirmed / read only");
    let storage_count=view.buildings().iter().filter(|b|b.stored_kwh.is_some()).count();
    let stored:f64=view.buildings().iter().filter_map(|b|b.stored_kwh).sum();
    let summary=format!("{} {} | {} {} | {} {}\n{} {}: {} kWh\n{} #{}",
        view.buildings().len(),t("Anlagen","Facilities"),view.fields().len(),t("Felder","Fields"),
        view.robots().len(),t("Roboter","Robots"),storage_count,t("Speicher","Storage"),
        lang.plain_decimal(stored,2),t("Host-Stand","Host frame"),view.confirmed_frame());
    let mut options=Vec::with_capacity(view.fields().len()+view.buildings().len()+view.robots().len());
    for field in view.fields(){
        options.push(guest_read_row(format!("{} #{}",t("Gasfeld","Gas field"),field.id.0),
            t("Tatsaechlich freigelegt; kein Durchflusswert.","Confirmed uncovered; no flow data.").into(),read_only.into()));
    }
    for building in view.buildings(){
        let mut detail=format!("{}: {} EUR",t("Bezahlt","Paid"),lang.plain_decimal(building.paid_euros,2));
        if let Some(stock)=building.stored_kwh{
            detail.push_str(&format!(" | {} kWh",lang.plain_decimal(stock,2)));
        }
        options.push(guest_read_row(format!("{} #{}",build_title(building.kind,lang),building.id.0),
            detail,read_only.into()));
    }
    for robot in view.robots(){
        let title=if robot.kind==RobotKind::Large{t("Grosser Roboter","Large robot")}else{t("Kleiner Roboter","Small robot")};
        let job=robot.job.map_or_else(||t("Kein Auftrag","No job").into(),|id|format!("{} #{}",t("Auftrag","Job"),id.0));
        let detail=format!("{} EUR | {}\n{} | {} {} m2",lang.plain_decimal(robot.paid_euros,2),
            activity_name(robot.activity,lang),job,t("Zuletzt","Last"),lang.plain_decimal(robot.last_confirmed_m2,3));
        options.push(guest_read_row(format!("{title} #{}",robot.id.0),detail,read_only.into()));
    }
    if options.is_empty(){
        options.push(guest_read_row(t("Noch keine Eintraege","No entries yet").into(),
            t("Host hat keine bezahlten Anlagen, Roboter oder freigelegten Felder bestaetigt.",
                "Host confirmed no paid facilities, robots or uncovered fields.").into(),read_only.into()));
    }
    let world=view.world();
    ForestBookIndustry{world:Some((world.epoch,world.profile)),summary,options}
}
/// Runs after the real session dispatch, owner finalizer and book_sync.
/// Open panel only requests the actual selected V14 snapshot. Loss of
/// source/clock/binding/lease hides it immediately; never reconstruct an
/// IndustryState, GasSites, robot/collider or flow visualization on Guest.
fn present_guest_industry(world:&mut World)->bool{
    if !world.contains_resource::<GuestIndustryRead>(){return false;}
    let page_open=world.get_resource::<cozy_menu::FieldState>()
        .is_some_and(|s|!s.is_hidden()&&s.page==cozy_menu::Page::Industry);
    if world.contains_resource::<NativeSessionPlay>(){
        world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|{
            world.resource_scope(|_,mut read:Mut<GuestIndustryRead>|{
                let interested=page_open&&play.bridge.role()==SessionRole::Guest&&!play.fatal_visual&&play.bridge.fault().is_none();
                // Optional presentation failure never interrupts gameplay.
                let _=read.sync(&mut play.bridge,interested);
            });
        });
    }
    if !page_open{
        world.remove_resource::<GuestIndustryPanelStamp>();set_ui(world,None);return true;
    }
    let lang=local_language(world);
    let view=world.get_resource::<NativeSessionPlay>()
        .filter(|p|p.bridge.role()==SessionRole::Guest&&!p.fatal_visual)
        .and_then(|p|{
            let view=world.get_resource::<GuestIndustryRead>()?.view(&p.bridge)?;
            let (binding,_,_,lease)=p.bridge.guest_industry_frontier()?;
            Some((view,binding,PanelLease(lease)))
        });
    if let Some((view,binding,lease))=view{
        let stamp=GuestIndustryPanelStamp{binding,lease,world:view.world(),source:view.source_sequence(),frame:view.confirmed_frame(),lang,combined:None};
        if world.get_resource::<GuestIndustryPanelStamp>()==Some(&stamp)&&world.contains_resource::<ForestBookIndustry>(){return true;}
        let data=guest_industry_ui(view,lang);
        world.insert_resource(stamp);set_ui(world,Some(data));
    }else{
        world.remove_resource::<GuestIndustryPanelStamp>();
        let pending=PendingGuestPanel{generator:false,lang};
        if world.get_resource::<PendingGuestPanel>()==Some(&pending)&&world.contains_resource::<ForestBookIndustry>(){return true;}
        let t=|de:&'static str,en:&'static str|lang.text(de,en);
        set_ui(world,Some(ForestBookIndustry{world:None,
            summary:t("Host-Industrie aktuell nicht bestaetigt.","Current Host industry unavailable.").into(),
            options:vec![guest_read_row(t("Warte auf Host","Waiting for Host").into(),
                t("Kein aktueller bestaetigter Lesestand; keine Anzeige alter Werte.",
                    "No current confirmed snapshot; stale data is hidden.").into(),t("Nur Ansicht","Read only").into())]}));
        world.insert_resource(pending);
    }
    true
}
/// Only the separately selected generator-inclusive Guest. Never use an
/// optional legacy V14 read or the old V17 body to infer V19 authority.
fn selected_generator_guest(world:&World)->bool{
    world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.role()==SessionRole::Guest
        &&p.bridge.hd_combined_generator_network_terms().is_some())
}
/// Dynamic companion carries actual current activity and receipt, but no
/// current storage stock, live gas/kWh flow or assigned JobId. Do not copy
/// any of those mutable fields from the static offer's historical snapshot.
fn guest_generator_industry_ui(view:&global_industry_state::IndustryView,
    dynamic:Option<&crate::transport::HdCombinedDynamicFrame>,lang:Language)->ForestBookIndustry{
    use crate::transport::{CombinedDynamicRobotActivity as DynActivity,CombinedDynamicRobotKind as DynKind};
    let t=|de:&'static str,en:&'static str|lang.text(de,en);
    let read_only=t("Host-bestaetigt / nur Ansicht","Host confirmed / read only");
    let as_of=view.confirmed_frame();
    let stored:f64=view.buildings().iter().filter_map(|b|b.stored_kwh).sum();
    let dynamic_status=dynamic.map_or_else(||t("Aktuelle Roboterdaten nicht bestaetigt","Current robot data unavailable").into(),
        |d|format!("{} #{}",t("Roboter Host-Rahmen","Robot Host frame"),d.frontier().frame));
    let summary=format!("{} {} | {} {} | {} {}\n{} #{}: {} kWh\n{}",
        view.buildings().len(),t("Anlagen","Facilities"),view.fields().len(),t("Felder","Fields"),
        view.robots().len(),t("Roboter","Robots"),t("Speicher beim Angebot","Storage as of offer"),as_of,
        lang.plain_decimal(stored,2),dynamic_status);
    let mut options=Vec::with_capacity(view.fields().len()+view.buildings().len()+view.robots().len()+1);
    options.push(guest_read_row(t("Bestaetigte Topologie","Confirmed topology").into(),
        format!("{} #{} | {}",t("Host-Angebot","Host offer"),as_of,
            t("Kein Live-Speicher-/Durchflusswert uebertragen.","No live storage or flow data transmitted.")),read_only.into()));
    for field in view.fields(){
        options.push(guest_read_row(format!("{} #{}",t("Gasfeld","Gas field"),field.id.0),
            t("Bestaetigt freigelegt; aktueller Fluss nicht uebertragen.","Confirmed uncovered; current flow unavailable.").into(),read_only.into()));
    }
    for building in view.buildings(){
        let mut detail=format!("{}: {} EUR",t("Bezahlt","Paid"),lang.plain_decimal(building.paid_euros,2));
        if let Some(stock)=building.stored_kwh{
            detail.push_str(&format!(" | {} #{}: {} kWh",t("Speicher beim Angebot","Storage as of offer"),as_of,lang.plain_decimal(stock,2)));
        }
        if matches!(building.kind,BuildKind::GasGenerator{..}){
            detail.push_str(t(" | Aktueller Strom-/Gasfluss nicht uebertragen."," | Current electricity/gas flow unavailable."));
        }
        options.push(guest_read_row(format!("{} #{}",build_title(building.kind,lang),building.id.0),detail,read_only.into()));
    }
    for (i,robot) in view.robots().iter().enumerate(){
        let title=if robot.kind==RobotKind::Large{t("Grosser Roboter","Large robot")}else{t("Kleiner Roboter","Small robot")};
        let expected=if robot.kind==RobotKind::Large{DynKind::Large}else{DynKind::Small};
        let current=dynamic.and_then(|d|d.robots().get(i).filter(|r|r.id==robot.id.0&&r.kind==expected).map(|r|(d.frontier().frame,r)));
        let detail=if let Some((frame,read))=current{
            let activity=match read.activity{DynActivity::Idle=>RobotActivity::Idle,DynActivity::Paused=>RobotActivity::Paused,
                DynActivity::WaitingSupply=>RobotActivity::WaitingSupply,DynActivity::Blocked=>RobotActivity::Blocked,
                DynActivity::Travelling=>RobotActivity::Travelling,DynActivity::Working=>RobotActivity::Working,DynActivity::Complete=>RobotActivity::Complete};
            format!("{} EUR | {}\n{} #{}: {} m2 | {}",lang.plain_decimal(robot.paid_euros,2),activity_name(activity,lang),
                t("Host-Rahmen","Host frame"),frame,lang.plain_decimal(read.confirmed_m2,3),t("Auftrag-ID nicht uebertragen","Job ID unavailable"))
        }else{
            format!("{} EUR | {}",lang.plain_decimal(robot.paid_euros,2),
                t("Aktueller Zustand/Schmelzmenge/Auftrag nicht bestaetigt.","Current activity/thaw/job unavailable."))
        };
        options.push(guest_read_row(format!("{title} #{}",robot.id.0),detail,read_only.into()));
    }
    let world=view.world();
    ForestBookIndustry{world:Some((world.epoch,world.profile)),summary,options}
}
/// Actual read-only V19 UI runs AFTER its own existing native proof and
/// reliable lease maintenance. A static offer survives only as an explicitly
/// as-of record under its current authenticated challenge (not as live stock).
fn present_selected_generator_guest(world:&mut World){
    if !selected_generator_guest(world){return;}
    let page_open=world.get_resource::<cozy_menu::FieldState>()
        .is_some_and(|s|!s.is_hidden()&&s.page==cozy_menu::Page::Industry);
    if !page_open{world.remove_resource::<GuestIndustryPanelStamp>();set_ui(world,None);return;}
    let lang=local_language(world);
    let read_world:&World=world;
    let selected=(||{
        let play=read_world.get_resource::<NativeSessionPlay>()?;let bridge=&play.bridge;
        if play.fatal_visual||bridge.fault().is_some()||bridge.hd_network_quarantined()||!bridge.guest_hd_combined_topology_acknowledged(){return None;}
        let read=read_world.get_resource::<GuestHdCombinedTopologyRead>()?;
        let frozen=read.generator_terms()?.frozen_identity_bytes().ok()?;
        if bridge.hd_combined_generator_network_terms()!=Some(frozen.as_slice()){return None;}
        let candidate=read.candidate(bridge)?;let view=candidate.view();
        let (binding,challenge,source,clock,lease)=bridge.guest_hd_combined_topology_frontier()?;
        if candidate.binding()!=binding||candidate.challenge()!=challenge||view.world()!=binding.world||!view.generator_selected()
            ||view.source_sequence()!=challenge.source||view.confirmed_frame()!=challenge.frame
            ||source<challenge.source||clock.confirmed_frame<challenge.frame{return None;}
        // The dynamic native stamp, source/clock and exact current paid roster
        // are all checked by the existing proof producer. A lost proof shows
        // no previous robot status or previous work, even in the same frame.
        let dynamic=if bridge.guest_industry_topology_control_ready(){
            read_world.get_resource::<GuestHdCombinedDynamicRead>().and_then(|d|d.candidate(bridge,read))
                .filter(|d|d.binding()==binding&&d.frontier().challenge==challenge&&d.frontier().source==source&&d.clock()==clock)
        }else{None};
        let stamp=GuestIndustryPanelStamp{binding,lease:PanelLease(lease),world:view.world(),source:view.source_sequence(),frame:view.confirmed_frame(),lang,
            combined:Some((binding,challenge,dynamic.map(|d|d.frontier())))};
        Some((stamp,view,dynamic))
    })();
    if let Some((stamp,view,dynamic))=selected{
        if world.get_resource::<GuestIndustryPanelStamp>()==Some(&stamp)&&world.contains_resource::<ForestBookIndustry>(){return;}
        let data=guest_generator_industry_ui(view,dynamic,lang);
        world.insert_resource(stamp);set_ui(world,Some(data));
    }else{
        world.remove_resource::<GuestIndustryPanelStamp>();
        let pending=PendingGuestPanel{generator:true,lang};
        if world.get_resource::<PendingGuestPanel>()==Some(&pending)&&world.contains_resource::<ForestBookIndustry>(){return;}
        let t=|de:&'static str,en:&'static str|lang.text(de,en);
        set_ui(world,Some(ForestBookIndustry{world:None,summary:t("Host-Topologie aktuell nicht bestaetigt.","Current Host topology unavailable.").into(),
            options:vec![guest_read_row(t("Warte auf Host","Waiting for Host").into(),
                t("Kein aktuelles authentifiziertes Angebot; keine alten Werte.","No current authenticated offer; stale values hidden.").into(),
                t("Nur Ansicht","Read only").into())]}));
        world.insert_resource(pending);
    }
}
fn present_ui(world:&mut World){
    if selected_generator_guest(world){return;} // post-proof selected V19 reader owns this panel
    if present_guest_industry(world){return;}
    world.remove_resource::<GuestIndustryPanelStamp>();
    let value=read_ui(world);set_ui(world,value);
}

#[cfg(test)]
mod e349_research_copy_tests{
    use super::*;
    #[test]fn presentation_only_completed_rank_cannot_enter_actual_command_queue(){
        let mut world=World::new(); // no session or wallet exists: must reject BEFORE any resource access
        assert!(queue(&mut world,1,1,Command::InspectRank{track:4,rank:3}).unwrap_err().contains("Nur-Ansicht"));
        assert!(queue(&mut world,1,1,Command::ReadOnly).unwrap_err().contains("Nur-Ansicht"));
    }
    #[test]fn published_research_detail_keeps_exact_missing_links_and_uncertain_effects(){
        let node=ResearchNode::new(ResearchTrack::Plasma,1);
        let mut row=native_industry::RankRead{
            node,confirmed_rank:0,effect_installed:false,access:Availability::Ready,
            quote:Some(global_research::ResearchQuote{node,status:global_research::QuoteStatus::MissingPrerequisite,
                price:Some(321.),current_factor:1.,target_factor:Some(1.2),
                missing:vec![ResearchNode::new(ResearchTrack::Geology,1)]}),
        };
        let details=research_card_detail(&row,false,Language::En);
        assert!(details.contains("321.00 EUR"));assert!(details.contains("Thermodynamics 1"));
        assert!(details.contains("Geology 1 (missing)"));assert!(details.contains("Effect not active"));
        assert!(!details.contains("×1.20"));
        row.effect_installed=true;
        let details=research_card_detail(&row,false,Language::En);
        assert!(details.contains("×1.00 → ×1.20"));assert!(details.contains("Geology 1 (missing)"));
    }
}
