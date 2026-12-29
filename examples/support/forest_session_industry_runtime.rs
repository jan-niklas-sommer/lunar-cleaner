//! Actual native fieldbook industry boundary. One existing E249 bridge,
//! one external owner, one pending view command, one confirmed frame. No
//! local wallet, frost field, supply clock or optimistic purchase.
use super::*;
use bevy::ecs::system::SystemState;
use cozy_menu::{ForestBookIndustry,ForestIndustryCommand as Command,ForestIndustryOption};
use global_extended_owner::{ExtendedSessionOwner,NativeResearchAccess};
use global_research::{ResearchNode,ResearchTrack};
use global_supply::{BuildKind,BuildingId,GasFieldId};
use native_industry::{NativeSessionIndustry,OfferId,BookAction,Availability,ActionOutcome,OfferTarget};
use native_industry_scene::{IndustryModels,IndustryPresentation,IndustryScene,BuildCandidate};
use native_robots::{RobotModels,RobotPresentation,RobotScene};
use global_automation::{RobotId,RobotKind,RobotActivity};
#[path="forest_session_station_runtime.rs"]
mod station_runtime;

#[derive(Clone,Copy)]
enum Candidate{Building(BuildCandidate),Robot{kind:RobotKind,ground:DVec3}}
#[derive(Resource)]
struct IndustryInput{home:DVec3,legacy_home:DVec3,combined_world:Option<replica::WorldIdentity>,pending:Option<(replica::WorldIdentity,Command)>,offer:Option<(OfferId,Candidate)>}
impl IndustryInput{fn clear(&mut self){self.pending=None;self.offer=None;}}

pub(super) fn home_direction(world:&World)->Result<DVec3,String>{
    let view=world.get_resource::<WorldView>().ok_or("actual forest layout missing")?;
    let mut homes=view.layout.villages().iter().filter(|v|v.is_homebase);
    let home=homes.next().ok_or("actual home anchor missing")?.direction;
    if homes.next().is_some(){return Err("ambiguous actual home anchor".into());}Ok(home)
}
pub(super) fn install(app:&mut App,industry:bool)->Result<(),String>{
    let home=home_direction(app.world())?;
    app.insert_resource(IndustryInput{home,legacy_home:home,combined_world:None,pending:None,offer:None})
        .init_resource::<NativeSessionIndustry>().init_resource::<IndustryPresentation>().init_resource::<RobotPresentation>()
        .init_resource::<station_runtime::NativeStationUi>();
    if industry{
        let bank=IndustryModels::load(app.world().resource::<AssetServer>());app.insert_resource(bank);
        let robots=RobotModels::load(app.world().resource::<AssetServer>());app.insert_resource(robots);
        native_gas::NativeGasSites::install(app.world_mut())?;
        app.add_systems(PreUpdate,(IndustryModels::refresh,native_gas::NativeGasSites::refresh,RobotModels::refresh).chain());
    }
    app.add_systems(Update,dispatch.after(native_fleet::dispatch_confirmed).before(finish_native_extended_frame).before(GlobalStreamingRenderSet))
        .add_systems(Update,present_ui.after(dispatch).after(native_book::book_sync));
    Ok(())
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
    station_runtime::clear(world);
    if let Some(mut input)=world.get_resource_mut::<IndustryInput>(){input.clear();input.home=input.legacy_home;input.combined_world=None;}
    if let Some(mut industry)=world.get_resource_mut::<NativeSessionIndustry>(){industry.clear();}
    if world.contains_resource::<IndustryPresentation>(){world.resource_scope(|w,mut p:Mut<IndustryPresentation>|p.clear(w));}
    if world.contains_resource::<RobotPresentation>(){world.resource_scope(|w,mut p:Mut<RobotPresentation>|p.clear(w));}
    if world.contains_resource::<native_gas::NativeGasSites>(){world.resource_scope(|w,mut p:Mut<native_gas::NativeGasSites>|p.clear(w));}
    world.remove_resource::<ForestBookIndustry>();
}
pub(super) fn queue(world:&mut World,epoch:u64,profile:u64,command:Command)->Result<(),String>{
    let state=world.resource::<cozy_menu::FieldState>();
    if state.is_hidden()||state.page!=cozy_menu::Page::Industry{return Err("Industrie-Feldbuch nicht aktiv.".into());}
    let expected=replica::WorldIdentity{epoch,profile};let play=world.get_resource::<NativeSessionPlay>().ok_or("Keine echte Runde.")?;
    let owner=world.get_resource::<ExtendedSessionOwner>().ok_or("Keine erweiterte Autoritaet.")?;
    if play.bridge.role()==SessionRole::Guest||play.bridge.extended_world_identity()!=Some(expected)||owner.world_identity()!=expected
        ||play.fatal_visual||play.bridge.fault().is_some()||owner.fault().is_some()||play.bridge.station_solo_pending()||owner.station_activation_pending(){return Err("Veraltete oder nicht lokale Industrieaktion.".into());}
    if world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return Err("Fahrzeug zuerst verlassen.".into());}
    if !world.get_resource::<IndustryInput>().is_some_and(|input|current_home_matches(world,play,owner,input)){
        return Err("Aktueller Industriebasis-Nachweis fehlt.".into());}
    let mut input=world.get_resource_mut::<IndustryInput>().ok_or("Industrie-Feldbuch nicht verbunden.")?;
    if input.pending.is_some(){return Err("Eine Industrieaktion ist bereits offen.".into());}
    input.pending=Some((expected,command));Ok(())
}
/// Local fieldbook research access, NOT an invented Workshop/Hangar station.
/// The exact actual grounded current actor must be near this frozen basis;
/// the owner separately gates all actual installed rank consumers and quotes.
struct ResearchAccess{identity:Option<replica::WorldIdentity>,source:Option<u64>,allowed:bool,scanner:bool,robots:bool}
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
        Self{identity:bridge.extended_world_identity(),source:bridge.source_sequence(),allowed,scanner:world.get_resource::<native_gas::NativeGasSites>().is_some_and(|g|g.confirms_catalogue(world,bridge.profile().identity())),
            robots:bridge.role()==SessionRole::Solo&&RobotModels::ready(world)}
    }
    fn bound(&self,b:&GlobalSessionBridge)->bool{self.allowed&&self.identity.is_some()&&b.extended_world_identity()==self.identity&&b.source_sequence()==self.source&&b.fault().is_none()}
}
impl NativeResearchAccess for ResearchAccess{
    fn local_rank_access(&self,b:&GlobalSessionBridge,_:ResearchNode)->bool{self.bound(b)}
    fn scanner_ready(&self,b:&GlobalSessionBridge)->bool{self.bound(b)&&self.scanner}
    fn robot_ready(&self,b:&GlobalSessionBridge)->bool{self.bound(b)&&self.robots}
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
    let ground=match kind{BuildKind::Gasanschluss{field}=>*supply.revealed_fields().get(&field).ok_or("Bestaetigtes Gasvorkommen fehlt.")?,_=>placement_ground(world,play,scene)?};
    let link=match kind{
        BuildKind::Speicher|BuildKind::Gasanschluss{..}=>None,
        BuildKind::Solarzelle{speicher}=>Some(supply.buildings().get(&speicher).filter(|s|s.kind==BuildKind::Speicher).ok_or("Bestaetigter Speicher fehlt.")?.ground),
        BuildKind::Pipeline{from}=>Some(supply.buildings().get(&from).filter(|s|matches!(s.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..})).ok_or("Bestaetigter Gasanschluss fehlt.")?.ground),
    };
    Ok(BuildCandidate{ground,kind,link})
}
fn current_robots<'a>(world:&'a World,play:&NativeSessionPlay,home:DVec3)->Option<RobotScene<'a>>{
    // Initial true robot view is Solo only. An actually occupied vehicle
    // must not be replaced by its old parked foot blocker; until the full
    // real vehicle envelope is available, pause robot work while seated.
    if world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return None;}
    RobotScene::current(world,play,home)
}
fn notice(world:&mut World,result:Result<String,String>,purchase:bool){
    let (text,cue)=match result{Ok(s)=>(s,if purchase{global_session_audio::MenuCue::Purchase}else{global_session_audio::MenuCue::Activate}),Err(s)=>(s,global_session_audio::MenuCue::Reject)};
    if world.resource::<cozy_menu::FieldState>().page==cozy_menu::Page::Industry{
        world.resource_mut::<cozy_menu::FieldState>().present_industry(text);
    }
    native_audio::menu_cue(world,cue);
}
fn handle_command(world:&mut World,play:&mut NativeSessionPlay,owner:&mut ExtendedSessionOwner,adapter:&mut NativeSessionIndustry,
    input:&mut IndustryInput,command:Command,contacts:&mut SystemState<SceneContactQuery>)->Result<(String,bool),String>{
    if world.resource::<cozy_menu::FieldState>().is_hidden()||world.resource::<cozy_menu::FieldState>().page!=cozy_menu::Page::Industry
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return Err("Lokaler Feldbuch-Zugang nicht bestaetigt.".into());}
    match command{
        Command::QuoteStation{..}|Command::ConfirmStation{..}=>Err("Originalstation braucht den aktuellen exklusiven Stationsauftrag.".into()),
        Command::QuoteStorage|Command::QuoteSolar{..}|Command::QuoteGasTap{..}|Command::QuotePipeline{..}=>{
            let kind=match command{Command::QuoteStorage=>BuildKind::Speicher,Command::QuoteSolar{storage_id}=>BuildKind::Solarzelle{speicher:BuildingId(storage_id)},
                Command::QuoteGasTap{field_id}=>BuildKind::Gasanschluss{field:GasFieldId(field_id)},Command::QuotePipeline{from_id}=>BuildKind::Pipeline{from:BuildingId(from_id)},_=>unreachable!()};
            if let Some((id,_))=input.offer.take(){adapter.cancel_offer(id);}
            let candidate={let scene=contacts.get(world).map_err(|_|"Keine native Bauzielabfrage.")?;placement(world,play,owner,kind,&scene)?};
            let mut scene=IndustryScene::current(world,play,owner,input.home,Some(candidate)).ok_or("Keine echte aktuelle Bauplatzpruefung.")?;
            let offer=adapter.quote_build(&mut play.bridge,owner,&mut scene,kind,candidate.ground)?;
            input.offer=Some((offer.id,Candidate::Building(candidate)));Ok((format!("Geprueftes Angebot: {:.2} EUR. Bitte ausdruecklich bestaetigen.",offer.euros),false))
        }
        Command::QuoteRobot{large}=>{
            let kind=if large{RobotKind::Large}else{RobotKind::Small};
            if let Some((id,_))=input.offer.take(){adapter.cancel_offer(id);}
            let ground={let scene=contacts.get(world).map_err(|_|"Keine native Roboter-Bauzielabfrage.")?;placement_ground(world,play,&scene)?};
            let robot=current_robots(world,play,input.home).ok_or("Echte lokale Roboter-Szene noch nicht bereit.")?;
            let mut scene=IndustryScene::current(world,play,owner,input.home,None).ok_or("Keine aktuelle Industrie-Szene.")?.with_robots(Some(robot));
            let offer=adapter.quote_robot(&mut play.bridge,owner,&mut scene,kind,ground)?;
            input.offer=Some((offer.id,Candidate::Robot{kind,ground}));Ok((format!("Geprueftes Roboter-Angebot: {:.2} EUR. Bitte bestaetigen.",offer.euros),false))
        }
        Command::ConfirmOffer{..}|Command::PurchaseRank{..}|Command::AssignRobot{..}|Command::PauseRobot{..}|Command::CancelRobot{..}=>{
            let (action,candidate)=match command {
                Command::ConfirmOffer{serial}=>{let (id,c)=input.offer.take().ok_or("Kein aktuelles Bauangebot.")?;
                    if id.serial()!=serial{input.offer=Some((id,c));return Err("Bauangebot nicht mehr aktuell.".into());}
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
            let fleet_selected=owner.fleet_profile().is_some();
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
                let mut scene=IndustryScene::current(world,play,owner,input.home,build).map(|s|s.with_robots(bots));
                adapter.dispatch_pending_with_fleet(&mut play.bridge,owner,scene.as_mut().map(|s|s as &mut dyn global_extended_owner::NativeIndustryScene),Some(&access),None)
            }.ok_or("Kein bestaetigter Industrieauftrag.")?;
            match result.outcome?{
                ActionOutcome::Built(id)=>Ok((format!("Anlage {} verbindlich gebaut.",id.0),true)),
                ActionOutcome::Rank(r)=>{if r.status==global_research::PurchaseStatus::Purchased{Ok((format!("Forschung Rang {} bestaetigt.",r.rank),true))}else{Err(format!("Forschung nicht gekauft: {:?}",r.status))}},
                ActionOutcome::RobotPurchased(id)=>Ok((format!("Roboter {} verbindlich gekauft.",id.0),true)),
                ActionOutcome::Assigned(id)=>Ok((format!("Arbeitsauftrag {} bestaetigt.",id.0),false)),
                ActionOutcome::Paused=>Ok(("Roboterbefehl bestaetigt.".into(),false)),
                ActionOutcome::Cancelled=>Ok(("Arbeitsauftrag beendet.".into(),false))
            }
        }
    }
}
fn tick_actual_industry<'a>(world:&'a World,play:&'a mut NativeSessionPlay,owner:&mut ExtendedSessionOwner,adapter:&mut NativeSessionIndustry,
    home:DVec3,allow_robot_work:bool,wet:Option<&'a mut MeltWetness>,fleet_power:Option<&'a mut fleet::Fleet>,fleet_body:Option<native_fleet::NativeFleetBodyRead>)->Result<(),String>{
    let working=allow_robot_work&&owner.industry().is_some_and(|s|s.robots().robots().values().any(|r|r.job().is_some()&&r.activity!=RobotActivity::Paused));
    let robots=if working{
        match (fleet_power.as_deref(),fleet_body){
            // Same pre-scope paid mechanical-body witness for the inverse
            // robot collision check, not an omitted Fleet or synthetic car.
            (Some(fleet),Some(body)) if !fleet.seated()&&!fleet.garage_open()=>RobotScene::current_with_fleet_body(world,play,home,body),
            (Some(_),_)=>None, // while seated or invalid, no robot work permits
            (None,_)=>current_robots(world,play,home),
        }
    }else{None};
    let scene=IndustryScene::current(world,play,owner,home,None);
    let scene=match (scene,fleet_power){
        (Some(s),Some(fleet))=>{
            let frame=play.bridge.extended_active_frame().ok_or("actual confirmed storage frame missing")?;
            Some(s.with_storage_power(&play.bridge,frame,fleet)?)
        },(Some(s),None)=>Some(s),(None,_)=>None,
    };
    let stream=world.resource::<GlobalStreamRender>();
    let NativeSessionPlay{bridge,pending,history_ready,..}=play;
    let mut scene=scene.map(|s|s.with_robots(robots).with_robot_sink(pending,stream,*history_ready,wet));
    adapter.tick_industry(bridge,owner,scene.as_mut().map(|s|s as &mut dyn global_extended_owner::NativeIndustryScene))?;Ok(())
}
/// Isolated live mutable borrow for the single same-frame storage transfer.
/// Legacy/no-storage profile never takes it. The original paid Fleet body
/// is read from the actual still-installed Resource first; robot traversal
/// cannot mistake a scoped-out parked vehicle for empty scene geometry.
fn tick_with_optional_storage(world:&mut World,play:&mut NativeSessionPlay,owner:&mut ExtendedSessionOwner,adapter:&mut NativeSessionIndustry,
    home:DVec3,allow_robot_work:bool,wet:Option<&mut MeltWetness>)->Result<(),String>{
    let eligible=owner.storage_power_enabled()&&play.bridge.role()==SessionRole::Solo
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
    let (valid_binding,quarantine,combined,coherent_pending,faulted)={let play=world.resource::<NativeSessionPlay>();let owner=world.resource::<ExtendedSessionOwner>();
        (current_home_matches(world,play,owner,world.resource::<IndustryInput>()),owner.station_activation_pending(),owner.combined_station_industry_enabled(),
            owner.station_activation_pending()==play.bridge.station_solo_pending(),play.fatal_visual||play.bridge.fault().is_some()||owner.fault().is_some())};
    if !valid_binding||!coherent_pending{let mut play=world.resource_mut::<NativeSessionPlay>();play.fatal_visual=true;play.status="Industrie-Basis/Quarantaene-Bindung ungueltig".into();return;}
    if faulted{
        world.resource_mut::<IndustryInput>().clear();world.resource_mut::<NativeSessionIndustry>().clear();return;
    }
    if quarantine{
        // No command, discovery, robot, kWh transfer, rank or industry
        // frame advances before the same actual combined owner is released.
        // Existing presentation synchronizes only already-paid/restored
        // immutable rows under the loading camera, with no simulation.
        if combined{if let Err(e)=sync_presentations(world){let mut play=world.resource_mut::<NativeSessionPlay>();play.fatal_visual=true;play.status=format!("Industrie-Restore-Darstellung: {e}");}}
        return;
    }
    // The station physical inspection uses the actual installed owner and
    // same canonical frame. Consume only its exact command from this one
    // existing pending slot before ordinary industry owner resource scopes.
    let pending=world.resource::<IndustryInput>().pending;
    let station=pending.filter(|(_,c)|station_runtime::is_command(*c));
    if station.is_some(){world.resource_mut::<IndustryInput>().pending=None;}
    station_runtime::dispatch(world,station,pending.is_some()&&station.is_none());
    world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|{
        world.resource_scope(|world,mut owner:Mut<ExtendedSessionOwner>|{
            world.resource_scope(|world,mut adapter:Mut<NativeSessionIndustry>|{
                world.resource_scope(|world,mut input:Mut<IndustryInput>|{
                    if play.fatal_visual||play.bridge.fault().is_some()||owner.fault().is_some(){input.clear();adapter.clear();return;}
                    let page=world.resource::<cozy_menu::FieldState>();
                    if page.is_hidden()||page.page!=cozy_menu::Page::Industry{if let Some((id,_))=input.offer.take(){adapter.cancel_offer(id);}input.pending=None;}
                    // A new paid original root may still await its presentation
                    // row. Do not let another robot traverse that changed yard
                    // until the immutable paid envelope is installed below.
                    let mut allow_robot_work=true;
                    if let Some((identity,command))=input.pending.take(){
                        if play.bridge.extended_world_identity()==Some(identity)&&owner.world_identity()==identity{
                            let result=handle_command(world,&mut play,&mut owner,&mut adapter,&mut input,command,contacts);
                            match result{Ok((text,paid))=>{allow_robot_work=!paid;notice(world,Ok(text),paid)},Err(error)=>notice(world,Err(error),false)}
                        }
                    }
                    if owner.industry().is_none()||play.bridge.extended_active_frame().is_none(){return;}
                    // Actual newly clear deterministic source, not a scanner
                    // hint or an arbitrary point. Revalidate exact stamp in
                    // the same bridge before invoking the owner once.
                    let gas=world.get_resource::<native_gas::NativeGasSites>().and_then(|g|g.next_reveal(world,&play,owner.industry().unwrap().supply().revealed_fields()));
                    if let Some(proof)=gas{
                        if let Some(scene)=IndustryScene::current(world,&play,&owner,input.home,None){
                            match scene.with_gas(&play.bridge,proof).and_then(|mut s|adapter.confirmed_field_discovery(&mut play.bridge,&mut owner,&mut s,proof.id,proof.ground)){
                                Ok(())=>play.status="Gasvorkommen bestaetigt freigelegt.".into(),Err(e)=>{play.fatal_visual=true;play.status=format!("Gasnachweis: {e}");return;}
                            }
                        }
                    }
                    let result=if world.contains_resource::<MeltWetness>(){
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
            world.resource_scope(|w,mut presentation:Mut<IndustryPresentation>|presentation.sync(w,home,frame,supply.buildings()))?;
            world.resource_scope(|w,mut gas:Mut<native_gas::NativeGasSites>|gas.sync(w,frame,observer,supply.revealed_fields(),supply.buildings()))?;
            world.resource_scope(|w,mut robot:Mut<RobotPresentation>|robot.sync(w,frame,frost,industry.robots().robots()))
        })
    })
}
fn availability(a:&Availability)->String{match a{Availability::Ready=>"Verfuegbar".into(),Availability::Disabled(reason)=>reason.label_de()}}
fn build_title(kind:BuildKind)->String{match kind{BuildKind::Speicher=>"Speicher".into(),BuildKind::Solarzelle{speicher}=>format!("Solarzelle an Speicher {}",speicher.0),BuildKind::Gasanschluss{field}=>format!("Gasanschluss {}",field.0),BuildKind::Pipeline{from}=>format!("Leitung ab {}",from.0)}}
fn read_ui(world:&World)->Option<ForestBookIndustry>{
    let state=world.get_resource::<cozy_menu::FieldState>()?;
    if state.is_hidden()||state.page!=cozy_menu::Page::Industry{return None;}
    let Some(input)=world.get_resource::<IndustryInput>() else{return Some(ForestBookIndustry{world:None,summary:"Nur im expliziten erweiterten Spielstand verfuegbar.".into(),options:vec![]});};
    let play=world.get_resource::<NativeSessionPlay>();let owner=world.get_resource::<ExtendedSessionOwner>();
    if play.zip(owner).is_some_and(|(p,o)|!current_home_matches(world,p,o,input)||o.station_activation_pending()){
        return Some(ForestBookIndustry{world:None,summary:"Industriebasis wird bestaetigt.".into(),options:vec![]});}
    let scene=play.zip(owner).and_then(|(p,o)|IndustryScene::current(world,p,o,input.home,None));let access=play.map(|p|ResearchAccess::current(world,p,input.home,owner));
    let data=world.get_resource::<NativeSessionIndustry>()?.snapshot(play.map(|p|&p.bridge),owner,world.get_resource::<WorldView>().map(|v|v.layout.as_ref()),
        scene.as_ref().map(|s|s as &dyn global_extended_owner::NativeIndustryScene),access.as_ref().map(|s|s as &dyn NativeResearchAccess));
    let Some(stamp)=data.stamp else{return Some(ForestBookIndustry{world:None,summary:availability(&data.supply.access),options:vec![]});};
    let storage_count=data.supply.buildings.iter().filter(|b|b.stored_kwh.is_some()).count();
    let stored:f64=data.supply.buildings.iter().filter_map(|b|b.stored_kwh).sum();
    let mut summary=format!("{:.2} EUR | {} Anlagen\n{} Speicher: {:.2} kWh | Gas {}",data.confirmed_wallet_euros?,data.supply.buildings.len(),storage_count,stored,data.supply.fields.len());
    let scanner=if let (Some(p),Some(o))=(play,owner){
        o.actual_gas_scanner_range(&p.bridge).ok().map(|range|{
            let result=world.get_resource::<native_gas::NativeGasSites>().zip(o.industry()).map(|(g,industry)|
                g.scanner_hint(world,p,range,industry.supply().revealed_fields()));
            match result{Some(Ok(Some((distance,bearing))))=>format!("Scanner: {:.1} m {}",distance,bearing),
                Some(Ok(None))=>"Scanner: kein Signal".into(),_=>"Scanner nicht bestaetigt".into()}
        })
    }else{None};
    let actual_charge=data.supply.flow.as_ref().and_then(|f|f.installed_power.iter().find_map(|r|{
        let global_supply::ConsumerId::Vehicle(tier)=r.consumer else{return None;};
        let wh=r.installed_kwh*1000.;let amount=if wh<0.01{"<0.01 Wh".into()}else{format!("{:.2} Wh",wh)};
        Some(format!("Speicher {} -> Fzg. {}: +{}",r.source.0,tier+1,amount))
    }));
    summary.push('\n');summary.push_str(actual_charge.as_deref().or(scanner.as_deref()).unwrap_or("Gasnetz: kein Gasverbraucher"));
    let mut options=Vec::new();
    let selected_station=owner.is_some_and(|o|o.station_selection().is_some());
    let combined=owner.is_some_and(|o|o.combined_station_industry_enabled());
    if selected_station{if let Some((station_summary,station_options))=station_runtime::options(world){
        if combined{
            // Preserve the actual station tier PLUS storage/actual flow or
            // scanner in the existing three compact header rows.
            summary=format!("{}\n{} Speicher: {:.2} kWh | Gas {}\n{}",station_summary.lines().next().unwrap_or("Station nicht bestaetigt"),
                storage_count,stored,data.supply.fields.len(),actual_charge.as_deref().or(scanner.as_deref()).unwrap_or("Gasnetz: kein Gasverbraucher"));
        }else{summary=station_summary;}
        options.extend(station_options);}}
    for &kind in &data.supply.build_targets{let (command,detail)=match kind{
        BuildKind::Speicher=>(Command::QuoteStorage,if owner.is_some_and(|o|o.storage_power_enabled()){"Freien Boden anvisieren; versorgt spaeter geparkte Fahrzeuge."}else{"Auf freien Bodenplatz zielen; echtes Angebot pruefen."}),
        BuildKind::Solarzelle{speicher}=>(Command::QuoteSolar{storage_id:speicher.0},"Auf freien Bodenplatz zielen; Solarkabel wird geprueft."),
        BuildKind::Gasanschluss{field}=>(Command::QuoteGasTap{field_id:field.0},"Freigelegtes Gasfeld auswaehlen; echte Bodenpruefung."),
        BuildKind::Pipeline{from}=>(Command::QuotePipeline{from_id:from.0},"Auf freien Bodenplatz zielen; physische Rohrstrecke pruefen."),
    };
        options.push(ForestIndustryOption{title:build_title(kind),detail:detail.into(),availability:availability(&data.supply.access),enabled:data.supply.access.enabled()&&input.pending.is_none(),command});
    }
    let robots_available=play.is_some_and(|p|p.bridge.role()==SessionRole::Solo&&RobotModels::ready(world))&&data.robotics.access.enabled();
    for (large,title) in [(false,"Kleiner Roboter"),(true,"Grosser Roboter")].into_iter().filter(|_|!selected_station||combined){
        options.push(ForestIndustryOption{title:title.into(),detail:"Auf einen freien Bodenplatz zielen; echtes Angebot pruefen.".into(),
            availability:if robots_available{availability(&data.robotics.access)}else{"Nur echter Solo-Roboterbetrieb".into()},enabled:robots_available&&input.pending.is_none(),command:Command::QuoteRobot{large}});
    }
    for robot in data.robotics.robots.iter(){
        let enabled=play.is_some_and(|p|RobotPresentation::control_available(world,p,robot.id))&&input.pending.is_none();
        let availability=if enabled{"Bestaetigter lokaler Zugang"}else{"Roboter nicht aktuell lokal erreichbar"};
        options.push(ForestIndustryOption{title:format!("Roboter {}: neuer Auftrag",robot.id.0),detail:format!("{} | Neues verschneites Ziel anvisieren",match robot.activity{RobotActivity::Idle=>"Bereit",RobotActivity::Paused=>"Pausiert",RobotActivity::WaitingSupply=>"Wartet auf Einsatzfreigabe",RobotActivity::Blocked=>"Weg blockiert",RobotActivity::Travelling=>"Faehrt zum Ziel",RobotActivity::Working=>"Arbeitet",RobotActivity::Complete=>"Abgeschlossen"}),availability:availability.into(),enabled,command:Command::AssignRobot{robot_id:robot.id.0}});
        if robot.job.is_some(){let paused=robot.activity!=RobotActivity::Paused;
            options.push(ForestIndustryOption{title:format!("Roboter {}: {}",robot.id.0,if paused{"Pause"}else{"Fortsetzen"}),detail:"Tatsaechlichen Arbeitsauftrag steuern.".into(),availability:availability.into(),enabled,command:Command::PauseRobot{robot_id:robot.id.0,paused}});
            options.push(ForestIndustryOption{title:format!("Roboter {}: Auftrag beenden",robot.id.0),detail:"Roboter bleibt bezahlt und vorhanden.".into(),availability:availability.into(),enabled,command:Command::CancelRobot{robot_id:robot.id.0}});
        }
    }
    if let Some(offer)=data.offer.filter(|o|input.offer.is_some_and(|(id,_)|id==o.id)){
        let title=match offer.target{OfferTarget::Build{kind,..}=>build_title(kind),OfferTarget::Robot(quote)=>if quote.kind==RobotKind::Large{"Grosser Roboter".into()}else{"Kleiner Roboter".into()}};
        options.push(ForestIndustryOption{title:format!("{} bestaetigen",title),detail:format!("Bestaetigtes Angebot: {:.2} EUR",offer.euros),availability:availability(&offer.access),enabled:offer.access.enabled()&&input.pending.is_none(),command:Command::ConfirmOffer{serial:offer.id.serial()}});
    }
    for r in data.research.ranks.iter().filter(|r|r.node.level==r.confirmed_rank+1){
        let price=r.quote.as_ref().and_then(|q|q.price).map_or("Kein Angebot.".into(),|p|format!("{:.2} EUR",p));
        options.push(ForestIndustryOption{title:format!("{} Rang {}",r.node.track.key(),r.node.level),detail:price,availability:availability(&r.access),enabled:r.access.enabled()&&input.pending.is_none(),command:Command::PurchaseRank{track:r.node.track as u8,rank:r.node.level}});
    }
    Some(ForestBookIndustry{world:Some((stamp.world.epoch,stamp.world.profile)),summary,options})
}
fn present_ui(world:&mut World){let value=read_ui(world);match value{Some(v)=>{if let Some(mut old)=world.get_resource_mut::<ForestBookIndustry>(){old.set_if_neq(v);}else{world.insert_resource(v);}},None=>{world.remove_resource::<ForestBookIndustry>();}}}
