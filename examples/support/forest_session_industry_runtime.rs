//! Actual native fieldbook industry boundary. One existing E249 bridge,
//! one external owner, one pending view command, one confirmed frame. No
//! local wallet, frost field, supply clock or optimistic purchase.
use super::*;
use bevy::ecs::system::SystemState;
use cozy_menu::{ForestBookIndustry,ForestIndustryCommand as Command,ForestIndustryOption};
use global_extended_owner::{ExtendedSessionOwner,NativeResearchAccess};
use global_research::{ResearchNode,ResearchTrack};
use global_supply::{BuildKind,BuildingId};
use native_industry::{NativeSessionIndustry,OfferId,BookAction,Availability,ActionOutcome,OfferTarget};
use native_industry_scene::{IndustryModels,IndustryPresentation,IndustryScene,BuildCandidate};

#[derive(Resource)]
struct IndustryInput{home:DVec3,pending:Option<(replica::WorldIdentity,Command)>,offer:Option<(OfferId,BuildCandidate)>}
impl IndustryInput{fn clear(&mut self){self.pending=None;self.offer=None;}}

pub(super) fn home_direction(world:&World)->Result<DVec3,String>{
    let view=world.get_resource::<WorldView>().ok_or("actual forest layout missing")?;
    let mut homes=view.layout.villages().iter().filter(|v|v.is_homebase);
    let home=homes.next().ok_or("actual home anchor missing")?.direction;
    if homes.next().is_some(){return Err("ambiguous actual home anchor".into());}Ok(home)
}
pub(super) fn install(app:&mut App,industry:bool)->Result<(),String>{
    let home=home_direction(app.world())?;
    app.insert_resource(IndustryInput{home,pending:None,offer:None})
        .init_resource::<NativeSessionIndustry>().init_resource::<IndustryPresentation>();
    if industry{
        let bank=IndustryModels::load(app.world().resource::<AssetServer>());app.insert_resource(bank);
        native_gas::NativeGasSites::install(app.world_mut())?;
        app.add_systems(PreUpdate,(IndustryModels::refresh,native_gas::NativeGasSites::refresh).chain());
    }
    app.add_systems(Update,dispatch.after(native_fleet::dispatch_confirmed).before(finish_native_extended_frame).before(GlobalStreamingRenderSet))
        .add_systems(Update,present_ui.after(dispatch).after(native_book::book_sync));
    Ok(())
}
pub(super) fn originals_ready(world:&World)->bool{IndustryModels::ready(world)&&native_gas::NativeGasSites::ready(world)}
pub(super) fn clear(world:&mut World){
    if let Some(mut input)=world.get_resource_mut::<IndustryInput>(){input.clear();}
    if let Some(mut industry)=world.get_resource_mut::<NativeSessionIndustry>(){industry.clear();}
    if world.contains_resource::<IndustryPresentation>(){world.resource_scope(|w,mut p:Mut<IndustryPresentation>|p.clear(w));}
    if world.contains_resource::<native_gas::NativeGasSites>(){world.resource_scope(|w,mut p:Mut<native_gas::NativeGasSites>|p.clear(w));}
    world.remove_resource::<ForestBookIndustry>();
}
pub(super) fn queue(world:&mut World,epoch:u64,profile:u64,command:Command)->Result<(),String>{
    let state=world.resource::<cozy_menu::FieldState>();
    if state.is_hidden()||state.page!=cozy_menu::Page::Industry{return Err("Industrie-Feldbuch nicht aktiv.".into());}
    let expected=replica::WorldIdentity{epoch,profile};let play=world.get_resource::<NativeSessionPlay>().ok_or("Keine echte Runde.")?;
    let owner=world.get_resource::<ExtendedSessionOwner>().ok_or("Keine erweiterte Autoritaet.")?;
    if play.bridge.role()==SessionRole::Guest||play.bridge.extended_world_identity()!=Some(expected)||owner.world_identity()!=expected
        ||play.fatal_visual||play.bridge.fault().is_some()||owner.fault().is_some(){return Err("Veraltete oder nicht lokale Industrieaktion.".into());}
    if world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return Err("Fahrzeug zuerst verlassen.".into());}
    let mut input=world.get_resource_mut::<IndustryInput>().ok_or("Industrie-Feldbuch nicht verbunden.")?;
    if input.pending.is_some(){return Err("Eine Industrieaktion ist bereits offen.".into());}
    input.pending=Some((expected,command));Ok(())
}
/// Local fieldbook research access, NOT an invented Workshop/Hangar station.
/// The exact actual grounded current actor must be near this frozen basis;
/// the owner separately gates all actual installed rank consumers and quotes.
struct ResearchAccess{identity:Option<replica::WorldIdentity>,source:Option<u64>,allowed:bool,scanner:bool}
impl ResearchAccess{
    fn current(world:&World,play:&NativeSessionPlay,home:DVec3)->Self{
        let bridge=&play.bridge;let position=bridge.runtime().movement().foot_body().normalize();
        let allowed=bridge.role()!=SessionRole::Guest&&bridge.runtime().movement().grounded()&&arc(position,home)<=native_industry_scene::INDUSTRY_YARD_M
            && !play.fatal_visual&&play.snow_ready&&play.history_ready&&bridge.fault().is_none()
            && play.object_stamp.is_some()&&bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())==play.object_stamp
            && world.get_resource::<Pilot>().is_some_and(|p|play.object_scene_frame==Some(p.frame))
            && world.get_resource::<WorldView>().is_some_and(|v|v.center.is_some())
            && !world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open());
        Self{identity:bridge.extended_world_identity(),source:bridge.source_sequence(),allowed,scanner:world.get_resource::<native_gas::NativeGasSites>().is_some_and(|g|g.confirms_catalogue(world,bridge.profile().identity()))}
    }
    fn bound(&self,b:&GlobalSessionBridge)->bool{self.allowed&&self.identity.is_some()&&b.extended_world_identity()==self.identity&&b.source_sequence()==self.source&&b.fault().is_none()}
}
impl NativeResearchAccess for ResearchAccess{
    fn local_rank_access(&self,b:&GlobalSessionBridge,node:ResearchNode)->bool{self.bound(b)&&node.track!=ResearchTrack::Robotics}
    fn scanner_ready(&self,b:&GlobalSessionBridge)->bool{self.bound(b)&&self.scanner}
}
fn placement(world:&World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,kind:BuildKind,scene:&SceneContactQuery)->Result<BuildCandidate,String>{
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
    let ground=view.terrain.ground_position(hit.direction).ok_or("Kein echter Bodenanker am Bauziel.")?;
    let link=match kind{BuildKind::Speicher=>None,BuildKind::Solarzelle{speicher}=>Some(owner.industry().and_then(|s|s.supply().buildings().get(&speicher))
        .filter(|s|s.kind==BuildKind::Speicher).ok_or("Bestaetigter Speicher fehlt.")?.ground),_=>return Err("Nicht angebundenes Baumodell.".into())};
    Ok(BuildCandidate{ground,kind,link})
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
        Command::QuoteStorage|Command::QuoteSolar{..}=>{
            let kind=match command{Command::QuoteStorage=>BuildKind::Speicher,Command::QuoteSolar{storage_id}=>BuildKind::Solarzelle{speicher:BuildingId(storage_id)},_=>unreachable!()};
            if let Some((id,_))=input.offer.take(){adapter.cancel_offer(id);}
            let candidate={let scene=contacts.get(world).map_err(|_|"Keine native Bauzielabfrage.")?;placement(world,play,owner,kind,&scene)?};
            let mut scene=IndustryScene::current(world,play,input.home,Some(candidate)).ok_or("Keine echte aktuelle Bauplatzpruefung.")?;
            let offer=adapter.quote_build(&mut play.bridge,owner,&mut scene,kind,candidate.ground)?;
            input.offer=Some((offer.id,candidate));Ok((format!("Geprueftes Angebot: {:.2} EUR. Bitte ausdruecklich bestaetigen.",offer.euros),false))
        }
        Command::ConfirmOffer{..}|Command::PurchaseRank{..}=>{
            let (action,candidate)=match command {
                Command::ConfirmOffer{serial}=>{let (id,c)=input.offer.take().ok_or("Kein aktuelles Bauangebot.")?;
                    if id.serial()!=serial{input.offer=Some((id,c));return Err("Bauangebot nicht mehr aktuell.".into());}
                    (BookAction::ConfirmOffer(id),Some(c))},
                Command::PurchaseRank{track,rank}=>{let track=ResearchTrack::ALL.get(track as usize).copied().ok_or("Unbekannter Forschungszweig.")?;
                    (BookAction::PurchaseRank(ResearchNode::new(track,rank)),None)},_=>unreachable!()};
            adapter.queue(&play.bridge,owner,action)?;
            let access=ResearchAccess::current(world,play,input.home);
            let result=world.resource_scope(|world,mut fleet:Mut<fleet::Fleet>| {
                // The raw Fleet resource is scoped out only after the actual
                // seat/garage gate above; no vehicle-owned action can leak.
                let mut scene=IndustryScene::current(world,play,input.home,candidate);
                adapter.dispatch_pending_with_fleet(&mut play.bridge,owner,scene.as_mut().map(|s|s as &mut dyn global_extended_owner::NativeIndustryScene),Some(&access),Some(&mut *fleet))
            }).ok_or("Kein bestaetigter Industrieauftrag.")?;
            match result.outcome?{
                ActionOutcome::Built(id)=>Ok((format!("Anlage {} verbindlich gebaut.",id.0),true)),
                ActionOutcome::Rank(r)=>{if r.status==global_research::PurchaseStatus::Purchased{Ok((format!("Forschung Rang {} bestaetigt.",r.rank),true))}else{Err(format!("Forschung nicht gekauft: {:?}",r.status))}},
                _=>Err("Industrieaktion nicht fuer diese native Seite freigegeben.".into())
            }
        }
        // New robot view commands are explicit unavailable until the actual
        // admitted robot scene/operation path is attached.
        #[allow(unreachable_patterns)]
        _=>Err("Roboterbetrieb noch nicht nativ angebunden.".into()),
    }
}
/// Exclusive actual external-domain dispatch once after Fleet and the main
/// accepted tick. Root's same frame finalizer always runs afterwards.
pub(super) fn dispatch(world:&mut World,contacts:&mut SystemState<SceneContactQuery>){
    if !world.contains_resource::<NativeSessionPlay>()||!world.contains_resource::<ExtendedSessionOwner>(){return;}
    world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|{
        world.resource_scope(|world,mut owner:Mut<ExtendedSessionOwner>|{
            world.resource_scope(|world,mut adapter:Mut<NativeSessionIndustry>|{
                world.resource_scope(|world,mut input:Mut<IndustryInput>|{
                    if play.fatal_visual||play.bridge.fault().is_some()||owner.fault().is_some(){input.clear();adapter.clear();return;}
                    let page=world.resource::<cozy_menu::FieldState>();
                    if page.is_hidden()||page.page!=cozy_menu::Page::Industry{if let Some((id,_))=input.offer.take(){adapter.cancel_offer(id);}input.pending=None;}
                    if let Some((identity,command))=input.pending.take(){
                        if play.bridge.extended_world_identity()==Some(identity)&&owner.world_identity()==identity{
                            let result=handle_command(world,&mut play,&mut owner,&mut adapter,&mut input,command,contacts);
                            match result{Ok((text,paid))=>notice(world,Ok(text),paid),Err(error)=>notice(world,Err(error),false)}
                        }
                    }
                    if owner.industry().is_none()||play.bridge.extended_active_frame().is_none(){return;}
                    // Actual newly clear deterministic source, not a scanner
                    // hint or an arbitrary point. Revalidate exact stamp in
                    // the same bridge before invoking the owner once.
                    let gas=world.get_resource::<native_gas::NativeGasSites>().and_then(|g|g.next_reveal(world,&play,owner.industry().unwrap().supply().revealed_fields()));
                    if let Some(proof)=gas{
                        if let Some(scene)=IndustryScene::current(world,&play,input.home,None){
                            match scene.with_gas(&play.bridge,proof).and_then(|mut s|adapter.confirmed_field_discovery(&mut play.bridge,&mut owner,&mut s,proof.id,proof.ground)){
                                Ok(())=>play.status="Gasvorkommen bestaetigt freigelegt.".into(),Err(e)=>{play.fatal_visual=true;play.status=format!("Gasnachweis: {e}");return;}
                            }
                        }
                    }
                    let mut scene=IndustryScene::current(world,&play,input.home,None);
                    if let Err(e)=adapter.tick_industry(&mut play.bridge,&mut owner,scene.as_mut().map(|s|s as &mut dyn global_extended_owner::NativeIndustryScene)){
                        play.fatal_visual=true;play.status=format!("Industrie-Rahmen: {e}");
                    }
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
    let home=world.resource::<IndustryInput>().home;let p=world.resource::<Pilot>();let (frame,observer)=(p.frame,p.dir);
    world.resource_scope(|world,owner:Mut<ExtendedSessionOwner>|{
        let Some(industry)=owner.industry() else{return Ok(());};let supply=industry.supply();
        world.resource_scope(|w,mut presentation:Mut<IndustryPresentation>|presentation.sync(w,home,frame,supply.buildings()))?;
        world.resource_scope(|w,mut gas:Mut<native_gas::NativeGasSites>|gas.sync(w,frame,observer,supply.revealed_fields()))
    })
}
fn availability(a:&Availability)->String{match a{Availability::Ready=>"Verfuegbar".into(),Availability::Disabled(reason)=>reason.label_de()}}
fn build_title(kind:BuildKind)->String{match kind{BuildKind::Speicher=>"Speicher".into(),BuildKind::Solarzelle{speicher}=>format!("Solarzelle an Speicher {}",speicher.0),BuildKind::Gasanschluss{..}=>"Gasanschluss".into(),BuildKind::Pipeline{..}=>"Leitung".into()}}
fn read_ui(world:&World)->Option<ForestBookIndustry>{
    let state=world.get_resource::<cozy_menu::FieldState>()?;
    if state.is_hidden()||state.page!=cozy_menu::Page::Industry{return None;}
    let Some(input)=world.get_resource::<IndustryInput>() else{return Some(ForestBookIndustry{world:None,summary:"Nur im expliziten erweiterten Spielstand verfuegbar.".into(),options:vec![]});};
    let play=world.get_resource::<NativeSessionPlay>();let owner=world.get_resource::<ExtendedSessionOwner>();
    let scene=play.and_then(|p|IndustryScene::current(world,p,input.home,None));let access=play.map(|p|ResearchAccess::current(world,p,input.home));
    let data=world.get_resource::<NativeSessionIndustry>()?.snapshot(play.map(|p|&p.bridge),owner,world.get_resource::<WorldView>().map(|v|v.layout.as_ref()),
        scene.as_ref().map(|s|s as &dyn global_extended_owner::NativeIndustryScene),access.as_ref().map(|s|s as &dyn NativeResearchAccess));
    let Some(stamp)=data.stamp else{return Some(ForestBookIndustry{world:None,summary:availability(&data.supply.access),options:vec![]});};
    let storage_count=data.supply.buildings.iter().filter(|b|b.stored_kwh.is_some()).count();
    let stored:f64=data.supply.buildings.iter().filter_map(|b|b.stored_kwh).sum();
    let mut summary=format!("{:.2} EUR | {} Anlagen\n{} Speicher: {:.2} kWh | Gas {}",data.confirmed_wallet_euros?,data.supply.buildings.len(),storage_count,stored,data.supply.fields.len());
    let scanner=if let (Some(p),Some(o))=(play,owner){
        o.actual_gas_scanner_range(&p.bridge).ok().map(|range|
            world.get_resource::<native_gas::NativeGasSites>().and_then(|g|g.scanner_hint(world,p,range,o.industry()?.supply().revealed_fields()))
                .map_or_else(||"Scanner: kein Signal".into(),|(distance,bearing)|format!("Scanner: {:.1} m {}",distance,bearing)))
    }else{None};
    summary.push('\n');summary.push_str(scanner.as_deref().unwrap_or("Gasnetz / Roboter noch offen"));
    let mut options=Vec::new();
    for &kind in &data.supply.build_targets{let command=match kind{BuildKind::Speicher=>Command::QuoteStorage,BuildKind::Solarzelle{speicher}=>Command::QuoteSolar{storage_id:speicher.0},_=>continue};
        options.push(ForestIndustryOption{title:build_title(kind),detail:"Auf einen freien Bodenplatz zielen; echtes Angebot pruefen.".into(),availability:availability(&data.supply.access),enabled:data.supply.access.enabled()&&input.pending.is_none(),command});
    }
    if let Some(offer)=data.offer.filter(|o|input.offer.is_some_and(|(id,_)|id==o.id)){
        let title=match offer.target{OfferTarget::Build{kind,..}=>build_title(kind),OfferTarget::Robot(_)=>"Roboter".into()};
        options.push(ForestIndustryOption{title:format!("{} bestaetigen",title),detail:format!("Bestaetigtes Angebot: {:.2} EUR",offer.euros),availability:availability(&offer.access),enabled:offer.access.enabled()&&input.pending.is_none(),command:Command::ConfirmOffer{serial:offer.id.serial()}});
    }
    for r in data.research.ranks.iter().filter(|r|r.node.level==r.confirmed_rank+1){
        let price=r.quote.as_ref().and_then(|q|q.price).map_or("Kein Angebot.".into(),|p|format!("{:.2} EUR",p));
        options.push(ForestIndustryOption{title:format!("{} Rang {}",r.node.track.key(),r.node.level),detail:price,availability:if r.node.track==ResearchTrack::Robotics{"Roboterbetrieb noch nicht nativ angebunden".into()}else{availability(&r.access)},enabled:r.access.enabled()&&input.pending.is_none()&&r.node.track!=ResearchTrack::Robotics,command:Command::PurchaseRank{track:r.node.track as u8,rank:r.node.level}});
    }
    Some(ForestBookIndustry{world:Some((stamp.world.epoch,stamp.world.profile)),summary,options})
}
fn present_ui(world:&mut World){let value=read_ui(world);match value{Some(v)=>{if let Some(mut old)=world.get_resource_mut::<ForestBookIndustry>(){old.set_if_neq(v);}else{world.insert_resource(v);}},None=>{world.remove_resource::<ForestBookIndustry>();}}}
